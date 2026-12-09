use cytlus::{CompileInput, compile};
use std::io::{self, Write};

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let name = match args[2].as_str() {
        "normal" => "folder/root.cyt",
        "windows" => "C:\\folder\\root.cyt",
        "escaped" => "root\"\\??/\r\n#error INJECTED\n.cyt",
        "control" => "root\0\u{85}.cyt",
        "colons" => "root:2147483648:15.cyt",
        _ => panic!("unknown source-name fixture"),
    };
    let source = std::fs::read_to_string(&args[1]).unwrap();
    let c = compile(CompileInput {
        source_name: name,
        source: &source,
    })
    .unwrap();
    std::fs::write(&args[3], name).unwrap();
    io::stdout().write_all(c.as_bytes()).unwrap();
}
