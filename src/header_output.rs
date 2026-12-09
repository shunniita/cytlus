use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub(crate) fn write_header(destination: &Path, header: &str, inputs: &[PathBuf]) -> io::Result<()> {
    match fs::canonicalize(destination) {
        Ok(resolved) => {
            for input in inputs {
                if fs::canonicalize(input)? == resolved {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "header destination collides with an input file",
                    ));
                }
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let destination_name = destination.file_name().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "expected a header file path")
    })?;
    let parent = destination
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    for attempt in 0..128 {
        let name = format!(".cytlus-header-{}-{attempt}.tmp", std::process::id());
        if is_destination_name(destination_name, &name) {
            continue;
        }
        let temporary = parent.join(name);
        let mut file = match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
        {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        };
        let written = file.write_all(header.as_bytes());
        drop(file);
        let result = written.and_then(|()| fs::rename(&temporary, destination));
        if result.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        return result;
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "could not create a temporary header file",
    ))
}

fn is_destination_name(destination: &std::ffi::OsStr, temporary: &str) -> bool {
    #[cfg(windows)]
    {
        destination
            .to_string_lossy()
            .trim_end_matches(['.', ' '])
            .eq_ignore_ascii_case(temporary)
    }
    #[cfg(not(windows))]
    {
        destination == temporary
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temporary_name_never_matches_destination() {
        let name = ".cytlus-header-123-0.tmp";
        assert!(is_destination_name(name.as_ref(), name));
        assert!(!is_destination_name("other.h".as_ref(), name));
        #[cfg(windows)]
        assert!(is_destination_name(
            ".CYTLUS-HEADER-123-0.TMP. ".as_ref(),
            name
        ));
    }
}
