//! Audition an external Apache-2.0 procedural source without integrating it.
use std::{env, error::Error, fs, path::PathBuf, time::Instant};
use thunder_synth::{Thunder, wav};

fn main() -> Result<(), Box<dyn Error>> {
    let output = PathBuf::from(env::args().nth(1).ok_or("supply output directory")?);
    fs::create_dir_all(&output)?;
    for seed in [7, 42, 1234] {
        for (kind, name) in [(Thunder::Clap, "clap"), (Thunder::Roll, "roll")] {
            let started = Instant::now();
            let bytes = wav(kind, seed);
            let elapsed = started.elapsed().as_secs_f64() * 1_000.0;
            fs::write(output.join(format!("texture_{name}_{seed}.wav")), bytes)?;
            println!("{name} seed {seed}: {elapsed:.3} ms (single shared-host observation)");
        }
    }
    Ok(())
}
