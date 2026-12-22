fn main() {
    if let Err(err) = hedaya::run() {
        eprintln!("Hedaya failed to start: {err:#}");
        std::process::exit(1);
    }
}
