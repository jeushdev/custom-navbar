// The program to install, given by build.ps1. Without it, the installer is only good for checking that it compiles.
fn main() {
    println!("cargo:rerun-if-env-changed=DOCKCRAFT_PROGRAM");
    let to = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("dockcraft.exe");
    match std::env::var("DOCKCRAFT_PROGRAM") {
        Ok(program) => {
            println!("cargo:rerun-if-changed={program}");
            std::fs::copy(program, to).expect("the program to install");
        }
        Err(_) => std::fs::write(to, b"").unwrap(),
    }
}
