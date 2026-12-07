const USAGE: &str = "Usage: logic-sim [FILE]

Opens the circuit in FILE, or an empty canvas if no FILE is given.
If FILE doesn't exist yet, Save writes the new circuit there.";

fn main() -> eframe::Result {
    let mut args = std::env::args_os().skip(1);
    let file = args.next();
    if args.next().is_some() {
        eprintln!("{USAGE}");
        std::process::exit(2);
    }
    if file.as_ref().is_some_and(|f| f == "-h" || f == "--help") {
        println!("{USAGE}");
        return Ok(());
    }

    let app = match file {
        Some(path) => logic_sim::LogicSimApp::open_file(path),
        None => logic_sim::LogicSimApp::default(),
    };
    if let Some(error) = app.error() {
        eprintln!("{error}");
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(app.title())
            .with_inner_size([1100.0, 720.0])
            .with_min_inner_size([480.0, 320.0]),
        ..Default::default()
    };
    eframe::run_native("Logic Sim", options, Box::new(|_cc| Ok(Box::new(app))))
}
