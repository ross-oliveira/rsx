use std::io::Read;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut check = false;
    let mut files = vec![];
    for arg in std::env::args().skip(1) {
        if arg == "--check" {
            check = true
        } else {
            files.push(arg)
        }
    }
    if files.is_empty() {
        files.push("-".into())
    }
    let mut changed = false;
    for path in files {
        let mut src = String::new();
        if path == "-" {
            std::io::stdin().read_to_string(&mut src)?;
        } else {
            src = std::fs::read_to_string(&path)?
        }
        let out = rsx_core::format(&src)?;
        if check {
            if src != out {
                eprintln!("{path} needs formatting");
                changed = true
            }
        } else if path == "-" {
            print!("{out}")
        } else if src != out {
            std::fs::write(path, out)?
        }
    }
    if changed {
        std::process::exit(1)
    }
    Ok(())
}
