fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args().nth(1).ok_or("usage: rsxc FILE.rsx")?;
    print!("{}", rsx_core::compile(&std::fs::read_to_string(path)?)?);
    Ok(())
}
