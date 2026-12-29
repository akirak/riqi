use riqi::dictionary::build_kana_dictionary;
use riqi::server::{ServerConfig, serve};
use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

enum Command {
    Serve(ServerConfig),
    BuildDictionary { source: PathBuf, output: PathBuf },
}

fn main() -> ExitCode {
    match parse_command() {
        Ok(Command::Serve(config)) => match serve(config) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("riqi: {err}");
                ExitCode::FAILURE
            }
        },
        Ok(Command::BuildDictionary { source, output }) => {
            match build_kana_dictionary(&source, &output) {
                Ok(stats) => {
                    println!(
                        "built kana-keyed dictionary from {} lexicon file(s) ({} entries) into {}",
                        stats.files,
                        stats.entries,
                        output.display()
                    );
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("riqi: {err}");
                    ExitCode::FAILURE
                }
            }
        }
        Err(err) => {
            eprintln!("riqi: {err}");
            eprintln!("usage:");
            eprintln!("  riqi serve [--socket PATH] [--db PATH] [--dictionary PATH] [--workers N]");
            eprintln!("  riqi build-dictionary --source IPADIC_DIR --output DICT_DIR");
            ExitCode::from(2)
        }
    }
}

fn parse_command() -> Result<Command, String> {
    let mut args = env::args().skip(1);
    let Some(command) = args.next() else {
        return Err("missing subcommand".into());
    };
    let rest: Vec<String> = args.collect();

    match command.as_str() {
        "serve" => parse_serve(&rest).map(Command::Serve),
        "build-dictionary" => parse_build_dictionary(&rest),
        other => Err(format!("unknown subcommand: {other}")),
    }
}

fn parse_serve(args: &[String]) -> Result<ServerConfig, String> {
    let mut socket_path = env::var("RIQI_SOCKET").unwrap_or_else(|_| "/run/riqi/riqi.sock".into());
    let mut db_path = env::var("RIQI_DB").unwrap_or_else(|_| "/var/lib/riqi/riqi.db".into());
    let mut dictionary_path =
        env::var("RIQI_DICTIONARY").unwrap_or_else(|_| "/var/lib/riqi/dictionary".into());
    let mut workers = match env::var("RIQI_WORKERS") {
        Ok(value) => value
            .parse::<usize>()
            .map_err(|_| "RIQI_WORKERS must be a positive integer")?,
        Err(_) => std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
            .min(8),
    };

    let mut index = 0;
    while index < args.len() {
        let flag = args[index].as_str();
        let value = args
            .get(index + 1)
            .ok_or_else(|| format!("{flag} requires a value"))?;
        match flag {
            "--socket" => socket_path = value.clone(),
            "--db" => db_path = value.clone(),
            "--dictionary" => dictionary_path = value.clone(),
            "--workers" => {
                workers = value
                    .parse::<usize>()
                    .map_err(|_| "--workers must be a positive integer")?;
            }
            other => return Err(format!("unknown serve option: {other}")),
        }
        index += 2;
    }
    if workers == 0 {
        return Err("--workers must be at least 1".into());
    }

    Ok(ServerConfig {
        socket_path: PathBuf::from(socket_path),
        db_path: PathBuf::from(db_path),
        dictionary_path: PathBuf::from(dictionary_path),
        workers,
    })
}

fn parse_build_dictionary(args: &[String]) -> Result<Command, String> {
    let mut source: Option<PathBuf> = None;
    let mut output: Option<PathBuf> = None;
    let mut index = 0;
    while index < args.len() {
        let flag = args[index].as_str();
        let value = args
            .get(index + 1)
            .ok_or_else(|| format!("{flag} requires a value"))?;
        match flag {
            "--source" => source = Some(PathBuf::from(value)),
            "--output" => output = Some(PathBuf::from(value)),
            other => return Err(format!("unknown build-dictionary option: {other}")),
        }
        index += 2;
    }
    let source = source.ok_or_else(|| "--source is required".to_string())?;
    let output = output.ok_or_else(|| "--output is required".to_string())?;
    Ok(Command::BuildDictionary { source, output })
}
