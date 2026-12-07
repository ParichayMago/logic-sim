fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Logic Sim")
            .with_inner_size([1100.0, 720.0])
            .with_min_inner_size([480.0, 320.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Logic Sim",
        options,
        Box::new(|_cc| Ok(Box::new(logic_sim::LogicSimApp::default()))),
    )
}
