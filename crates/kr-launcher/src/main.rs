use std::path::PathBuf;

fn main() {
    let mut game_dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut port: u16 = 39312;
    let mut verbose = false;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--game-dir" => {
                if let Some(val) = args.next() {
                    game_dir = PathBuf::from(val);
                }
            }
            "--port" => {
                if let Some(val) = args.next() {
                    if let Ok(p) = val.parse::<u16>() {
                        port = p;
                    }
                }
            }
            "--verbose" | "-v" => verbose = true,
            _ => {}
        }
    }

    if let Err(e) = kr_launcher::server::run_server(game_dir, port, verbose) {
        eprintln!("kr-launcher failed to bind 127.0.0.1:{port}: {e}");
        std::process::exit(1);
    }
}
