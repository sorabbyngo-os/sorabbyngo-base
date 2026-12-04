fn main() {
    let plain = std::env::args().any(|arg| arg == "--plain");
    let logo = sorabbyngo_fetch::logo::render_fast_logo(plain);
    sorabbyngo_fetch::system::print_fast_info_with_logo(logo);
}
