use anyhow::{Context, Result, anyhow, bail};
use riqi::client::{ConvertOptions, QueryOptions, ReplOptions, run_convert, run_repl};
use riqi::dictionary::build_kana_dictionary;
use riqi::server::{ServerConfig, serve};
use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

enum Command {
    Serve(ServerConfig),
    BuildDictionary { source: PathBuf, output: PathBuf },
    Convert(ConvertOptions),
    Repl(ReplOptions),
}

struct ParsedConversionFlags {
    input: Vec<String>,
    query: QueryOptions,
    temporary: bool,
    dictionary: Option<PathBuf>,
    socket: Option<PathBuf>,
    pretty: bool,
}

fn main() -> ExitCode {
    match parse_command() {
        Ok(Command::Serve(config)) => match serve(config) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("riqi: {err:#}");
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
                    eprintln!("riqi: {err:#}");
                    ExitCode::FAILURE
                }
            }
        }
        Ok(Command::Convert(options)) => match run_convert(&options) {
            Ok(result) => {
                println!("{}", result.output);
                if result.api_error {
                    ExitCode::from(1)
                } else {
                    ExitCode::SUCCESS
                }
            }
            Err(err) => {
                eprintln!("riqi: {err:#}");
                ExitCode::from(2)
            }
        },
        Ok(Command::Repl(options)) => match run_repl(&options) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("riqi: {err:#}");
                ExitCode::from(2)
            }
        },
        Err(err) => {
            eprintln!("riqi: {err:#}");
            eprintln!("usage:");
            eprintln!("  riqi serve [--socket PATH] [--db PATH] [--dictionary PATH] [--workers N]");
            eprintln!("  riqi build-dictionary --source IPADIC_DIR --output DICT_DIR");
            eprintln!(
                "  riqi convert [--temporary] [--pretty] [--source-language TAG] [--target-language TAG] \
                 [--before TEXT] [--after TEXT] [--limit N] [--dictionary PATH] [--socket PATH] INPUT..."
            );
            eprintln!(
                "  riqi repl [--temporary] [--source-language TAG] [--target-language TAG] [--before TEXT] \
                 [--after TEXT] [--limit N] [--dictionary PATH] [--socket PATH]"
            );
            ExitCode::from(2)
        }
    }
}

fn parse_command() -> Result<Command> {
    let mut args = env::args().skip(1);
    let Some(command) = args.next() else {
        bail!("missing subcommand");
    };
    let rest: Vec<String> = args.collect();

    match command.as_str() {
        "serve" => parse_serve(&rest).map(Command::Serve),
        "build-dictionary" => parse_build_dictionary(&rest),
        "convert" => parse_convert(&rest).map(Command::Convert),
        "repl" => parse_repl(&rest).map(Command::Repl),
        other => bail!("unknown subcommand: {other}"),
    }
}

fn parse_serve(args: &[String]) -> Result<ServerConfig> {
    let mut socket_path = env::var("RIQI_SOCKET").unwrap_or_else(|_| "/run/riqi/riqi.sock".into());
    let mut db_path = env::var("RIQI_DB").unwrap_or_else(|_| "/var/lib/riqi/riqi.db".into());
    let mut dictionary_path =
        env::var("RIQI_DICTIONARY").unwrap_or_else(|_| "/var/lib/riqi/dictionary".into());
    let mut workers = match env::var("RIQI_WORKERS") {
        Ok(value) => value
            .parse::<usize>()
            .context("RIQI_WORKERS must be a positive integer")?,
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
            .ok_or_else(|| anyhow!("{flag} requires a value"))?;
        match flag {
            "--socket" => socket_path = value.clone(),
            "--db" => db_path = value.clone(),
            "--dictionary" => dictionary_path = value.clone(),
            "--workers" => {
                workers = value
                    .parse::<usize>()
                    .context("--workers must be a positive integer")?;
            }
            other => bail!("unknown serve option: {other}"),
        }
        index += 2;
    }
    if workers == 0 {
        bail!("--workers must be at least 1");
    }

    Ok(ServerConfig {
        socket_path: PathBuf::from(socket_path),
        db_path: PathBuf::from(db_path),
        dictionary_path: PathBuf::from(dictionary_path),
        workers,
    })
}

fn parse_build_dictionary(args: &[String]) -> Result<Command> {
    let mut source: Option<PathBuf> = None;
    let mut output: Option<PathBuf> = None;
    let mut index = 0;
    while index < args.len() {
        let flag = args[index].as_str();
        let value = args
            .get(index + 1)
            .ok_or_else(|| anyhow!("{flag} requires a value"))?;
        match flag {
            "--source" => source = Some(PathBuf::from(value)),
            "--output" => output = Some(PathBuf::from(value)),
            other => bail!("unknown build-dictionary option: {other}"),
        }
        index += 2;
    }
    let source = source.context("--source is required")?;
    let output = output.context("--output is required")?;
    Ok(Command::BuildDictionary { source, output })
}

fn parse_common_flags(
    args: &[String],
    command_name: &str,
    allow_pretty: bool,
) -> Result<ParsedConversionFlags> {
    let mut input = Vec::new();
    let mut query = QueryOptions::default();
    let mut temporary = false;
    let mut dictionary = None;
    let mut socket = None;
    let mut pretty = false;
    let mut end_of_options = false;

    let mut index = 0;
    while index < args.len() {
        let arg = args[index].as_str();
        if end_of_options {
            input.push(arg.to_string());
            index += 1;
            continue;
        }

        match arg {
            "--" => {
                end_of_options = true;
                index += 1;
            }
            "--pretty" if allow_pretty => {
                pretty = true;
                index += 1;
            }
            "--temporary" => {
                temporary = true;
                index += 1;
            }
            "--source-language" => {
                query.source_language = Some(next_value(args, &mut index, arg)?);
            }
            "--target-language" => {
                query.target_language = Some(next_value(args, &mut index, arg)?);
            }
            "--before" => {
                query.before = Some(next_value(args, &mut index, arg)?);
            }
            "--after" => {
                query.after = Some(next_value(args, &mut index, arg)?);
            }
            "--limit" => {
                let value = next_value(args, &mut index, arg)?;
                query.limit = Some(
                    value
                        .parse::<usize>()
                        .context("--limit must be a non-negative integer")?,
                );
            }
            "--dictionary" => {
                dictionary = Some(PathBuf::from(next_value(args, &mut index, arg)?));
            }
            "--socket" => {
                socket = Some(PathBuf::from(next_value(args, &mut index, arg)?));
            }
            other if other.starts_with("--") => {
                bail!("unknown {command_name} option: {other}");
            }
            _ => {
                input.push(arg.to_string());
                index += 1;
            }
        }
    }

    Ok(ParsedConversionFlags {
        input,
        query,
        temporary,
        dictionary,
        socket,
        pretty,
    })
}

fn parse_convert(args: &[String]) -> Result<ConvertOptions> {
    let parsed = parse_common_flags(args, "convert", true)?;
    if parsed.input.is_empty() {
        bail!("convert requires at least one input argument");
    }
    Ok(ConvertOptions {
        input: parsed.input,
        query: parsed.query,
        temporary: parsed.temporary,
        dictionary: parsed.dictionary,
        socket: parsed.socket,
        pretty: parsed.pretty,
    })
}

fn parse_repl(args: &[String]) -> Result<ReplOptions> {
    let parsed = parse_common_flags(args, "repl", false)?;
    if !parsed.input.is_empty() {
        bail!("repl does not take positional input arguments");
    }
    Ok(ReplOptions {
        query: parsed.query,
        temporary: parsed.temporary,
        dictionary: parsed.dictionary,
        socket: parsed.socket,
    })
}

fn next_value(args: &[String], index: &mut usize, flag: &str) -> Result<String> {
    let value = args
        .get(*index + 1)
        .ok_or_else(|| anyhow!("{flag} requires a value"))?
        .clone();
    *index += 2;
    Ok(value)
}
