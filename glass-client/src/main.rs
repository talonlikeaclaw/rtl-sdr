use glass_client::app::GlassClient;
use rust_glass::{run, Options};

fn main() -> Result<(), String> {
    let options = Options {
        title: "glass-client".into(),
        size: (1180.0, 780.0),
        min_size: (720.0, 480.0),
        ..Options::default()
    };
    run(options, GlassClient::default())
}
