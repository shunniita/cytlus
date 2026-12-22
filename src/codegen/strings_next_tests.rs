use super::*;
use std::{io::Write, process::Command};

#[test]
fn next_char_all_scalars_and_guard_page() {
    let root = std::env::var_os("CYTLUS_UNIT_TEST_OUTPUT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/str-next-tests")
        });
    let dir = root.join(format!("str-next-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let oracle = dir.join("scalars.bin");
    let mut file = std::io::BufWriter::new(std::fs::File::create(&oracle).unwrap());
    for ch in (0..=0x10ffff).filter_map(char::from_u32) {
        let mut bytes = [0; 4];
        let width = ch.encode_utf8(&mut bytes).len();
        file.write_all(&[width as u8]).unwrap();
        file.write_all(&bytes).unwrap();
        file.write_all(&(ch as u32).to_le_bytes()).unwrap();
    }
    file.flush().unwrap();
    let names = super::tests::names();
    let declaration = string_support(
        &names,
        StringHelperNeeds {
            next_char: false,
            eq: false,
            compare: false,
            at_signed: false,
            at_unsigned: false,
            c_string: false,
        },
        None,
    )
    .join("\n");
    assert!(!declaration.contains("next_char"));
    let helper = next_char_helper(&names, "next_char");
    let compilers: Vec<_> = ["gcc", "clang"]
        .into_iter()
        .filter(|compiler| {
            Command::new(compiler)
                .arg("--version")
                .output()
                .is_ok_and(|output| output.status.success())
        })
        .collect();
    assert!(!compilers.is_empty(), "GCC or Clang is required");
    for compiler in compilers {
        for profile in ["hosted", "freestanding"] {
            let preamble = if profile == "hosted" {
                "#include <stdint.h>\ntypedef int64_t i64; typedef uint32_t u32;"
            } else {
                "typedef signed long long i64; typedef unsigned int u32;"
            };
            let harness = r#"
#include <stdio.h>
#include <string.h>
#ifdef _WIN32
#include <windows.h>
#else
#include <sys/mman.h>
#include <sys/resource.h>
#include <unistd.h>
#include <fcntl.h>
#endif
int main(int argc, char **argv) {
#ifdef _WIN32
    SYSTEM_INFO info;
    GetSystemInfo(&info);
    unsigned char *page = VirtualAlloc(NULL, 2 * info.dwPageSize, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
    DWORD old;
    if (!page || !VirtualProtect(page + info.dwPageSize, info.dwPageSize, PAGE_NOACCESS, &old)) return 2;
    size_t page_size = info.dwPageSize;
#else
    struct rlimit limit = { 0, 0 };
    if (setrlimit(RLIMIT_CORE, &limit)) return 2;
    long size = sysconf(_SC_PAGESIZE);
    if (size <= 0) return 2;
    size_t page_size = (size_t)size;
    int fd = open("/dev/zero", O_RDWR);
    if (fd < 0) return 2;
    unsigned char *page = mmap(NULL, 2 * page_size, PROT_READ | PROT_WRITE, MAP_PRIVATE, fd, 0);
    close(fd);
    if (page == MAP_FAILED || mprotect(page + page_size, page_size, PROT_NONE)) return 2;
#endif
    if (argc != 2) return 3;
    FILE *f = fopen(argv[1], "rb");
    if (!f) return 4;
    unsigned char record[9];
    unsigned count = 0;
    while (fread(record, 1, 9, f) == 9) {
        i64 len = record[0] + 1;
        unsigned char *data = page + page_size - len;
        data[0] = 'x';
        memcpy(data + 1, record + 1, record[0]);
        u32 expected = (u32)record[5] | ((u32)record[6] << 8) | ((u32)record[7] << 16) | ((u32)record[8] << 24);
        cytlus_str value = { data, len };
        i64 index = 0;
        if (next_char(value, &index) != 'x' || index != 1) return 5;
        if (next_char(value, &index) != expected || index != len) return 6;
        if (index < value.cytlus_len) return 7;
        ++count;
    }
    if (ferror(f) || count != 1112064) return 8;
    fclose(f);
#ifdef _WIN32
    VirtualFree(page, 0, MEM_RELEASE);
#else
    munmap(page, 2 * page_size);
#endif
    return 0;
}
"#;
            let source = dir.join(format!("{compiler}-{profile}.c"));
            let exe = source.with_extension("exe");
            std::fs::write(
                &source,
                format!("{preamble}\n{declaration}\n{helper}\n{harness}"),
            )
            .unwrap();
            let mut command = Command::new(compiler);
            command.args([
                "-std=c11",
                "-pedantic-errors",
                "-Wall",
                "-Wextra",
                "-Werror",
            ]);
            if profile == "freestanding" {
                command.arg("-ffreestanding");
            }
            let built = command.arg(&source).arg("-o").arg(&exe).output().unwrap();
            assert!(
                built.status.success(),
                "{}",
                String::from_utf8_lossy(&built.stderr)
            );
            let run = Command::new(&exe).arg(&oracle).output().unwrap();
            assert!(
                run.status.success(),
                "{compiler}/{profile}: {:?}",
                run.status
            );
            // Independently prove the guard catches even a single read past allocation.
            let mutated = helper.replacen("{\n", "{\n    volatile unsigned char overread = cytlus_str_value.cytlus_bytes[cytlus_str_value.cytlus_len]; (void)overread;\n", 1);
            let source = dir.join(format!("{compiler}-{profile}-mutation.c"));
            let exe = source.with_extension("exe");
            std::fs::write(
                &source,
                format!("{preamble}\n{declaration}\n{mutated}\n{harness}"),
            )
            .unwrap();
            let built = Command::new(compiler)
                .arg(&source)
                .arg("-o")
                .arg(&exe)
                .output()
                .unwrap();
            assert!(built.status.success());
            let status = Command::new(&exe).arg(&oracle).output().unwrap().status;
            #[cfg(windows)]
            assert_eq!(
                status.code(),
                Some(-1073741819),
                "expected access violation"
            );
            #[cfg(unix)]
            {
                use std::os::unix::process::ExitStatusExt;
                assert_eq!(status.signal(), Some(11), "expected SIGSEGV");
            }
        }
    }
}
