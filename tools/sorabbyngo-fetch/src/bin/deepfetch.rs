fn main() {
    let plain = std::env::args().any(|arg| arg == "--plain");
    let logo = sorabbyngo_fetch::logo::render_deep_logo(plain);
    sorabbyngo_fetch::system::print_info_with_logo(logo);
}
