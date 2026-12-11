//! Gera uma imagem a partir de um texto com um modelo de difusão local.
//! Recebe o pedido em JSON pela entrada padrão e avisa o andamento pela saída:
//!   P <passo> <total>   a cada passo
//!   OK                  quando a imagem foi gravada
//!   ERR <motivo>        se falhou
#![cfg_attr(windows, windows_subsystem = "console")]

use diffusion_rs::api::{gen_img_with_progress, ConfigBuilder, ModelConfigBuilder};
use serde::Deserialize;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::mpsc::channel;

#[derive(Deserialize)]
struct Job {
    model: PathBuf,
    output: PathBuf,
    prompt: String,
    #[serde(default)]
    negative: String,
    width: i32,
    height: i32,
    steps: i32,
    cfg: f32,
    seed: i64,
}

fn run(job: Job) -> Result<(), String> {
    let mut model = ModelConfigBuilder::default().model(job.model).build().map_err(|e| e.to_string())?;
    let config = ConfigBuilder::default()
        .prompt(job.prompt)
        .negative_prompt(job.negative)
        .width(job.width)
        .height(job.height)
        .steps(job.steps)
        .cfg_scale(job.cfg)
        .seed(job.seed)
        .output(job.output)
        .build()
        .map_err(|e| e.to_string())?;
    let (tx, rx) = channel();
    let watcher = std::thread::spawn(move || {
        for p in rx {
            println!("P {p:?}");
            let _ = std::io::stdout().flush();
        }
    });
    let r = gen_img_with_progress(&config, &mut model, tx).map_err(|e| e.to_string());
    let _ = watcher.join();
    r
}

fn main() {
    let mut input = String::new();
    let job = std::io::stdin().read_to_string(&mut input).map_err(|e| e.to_string()).and_then(|_| serde_json::from_str::<Job>(&input).map_err(|e| e.to_string()));
    match job.and_then(run) {
        Ok(()) => println!("OK"),
        Err(e) => {
            println!("ERR {}", e.replace('\n', " "));
            std::process::exit(1);
        }
    }
}