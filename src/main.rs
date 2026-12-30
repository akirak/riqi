use clap::error::ErrorKind;
use clap::{Args, CommandFactory, Parser, Subcommand, ValueHint};
use clap_complete::{Shell, generate};
use riqi::client::{ConvertOptions, QueryOptions, ReplOptions, run_convert, run_repl};
use riqi::dictionary::build_kana_dictionary;
use riqi::server::{ServerConfig, serve};
use std::path::PathBuf;
use std::process::ExitCode;

const DEFAULT_SOCKET_PATH: &str = "/run/riqi/riqi.sock";
const DEFAULT_DB_PATH: &str = "/var/lib/riqi/riqi.db";
const DEFAULT_DICTIONARY_PATH: &str = "/var/lib/riqi/dictionary";

enum Command {
    Serve(ServerConfig),
    BuildDictionary { source: PathBuf, output: PathBuf },
    Convert(ConvertOptions),
    Repl(ReplOptions),
    Completions(Shell),
}

#[derive(Parser)]
#[command(
    name = "riqi",
    version,
    about = "Kana-kanji conversion server and client"
)]
struct Cli {
    #[command(subcommand)]
    command: CliCommand,
}

#[derive(Subcommand)]
enum CliCommand {
    /// Run the conversion server
    Serve(ServeArgs),
    /// Build a kana-keyed dictionary from an unpacked IPADIC source directory
    BuildDictionary(BuildDictionaryArgs),
    /// Convert one body of text and print the JSON response
    Convert(ConvertArgs),
    /// Convert each non-empty input line and print plain candidate text
    Repl(ReplArgs),
    /// Generate shell completion scripts
    Completions(CompletionsArgs),
}

#[derive(Args)]
struct CompletionsArgs {
    /// Shell to generate completions for
    #[arg(value_enum)]
    shell: Shell,
}

#[derive(Args)]
struct ServeArgs {
    /// UNIX socket to listen on
    #[arg(
        long,
        env = "RIQI_SOCKET",
        default_value = DEFAULT_SOCKET_PATH,
        value_hint = ValueHint::FilePath
    )]
    socket: PathBuf,
    /// SQLite database path
    #[arg(
        long,
        env = "RIQI_DB",
        default_value = DEFAULT_DB_PATH,
        value_hint = ValueHint::FilePath
    )]
    db: PathBuf,
    /// Kana-keyed dictionary directory
    #[arg(
        long,
        env = "RIQI_DICTIONARY",
        default_value = DEFAULT_DICTIONARY_PATH,
        value_hint = ValueHint::DirPath
    )]
    dictionary: PathBuf,
    /// Number of conversion workers
    #[arg(long, env = "RIQI_WORKERS", value_parser = parse_workers)]
    workers: Option<usize>,
}

#[derive(Args)]
struct BuildDictionaryArgs {
    /// Unpacked IPADIC source directory
    #[arg(long, value_name = "IPADIC_DIR", value_hint = ValueHint::DirPath)]
    source: PathBuf,
    /// Output dictionary directory
    #[arg(long, value_name = "DICT_DIR", value_hint = ValueHint::DirPath)]
    output: PathBuf,
}

#[derive(Args)]
struct ConnectionArgs {
    /// Use an ephemeral in-process server
    #[arg(long)]
    temporary: bool,
    /// Kana-keyed dictionary directory for temporary mode
    #[arg(long, value_hint = ValueHint::DirPath)]
    dictionary: Option<PathBuf>,
    /// Existing server socket to connect to
    #[arg(long, value_hint = ValueHint::FilePath)]
    socket: Option<PathBuf>,
}

#[derive(Args)]
struct QueryArgs {
    /// Source language tag for the body
    #[arg(long, value_name = "TAG")]
    source_language: Option<String>,
    /// Target language tag for candidates
    #[arg(long, value_name = "TAG")]
    target_language: Option<String>,
    /// Surrounding text before the body
    #[arg(long, value_name = "TEXT")]
    before: Option<String>,
    /// Surrounding text after the body
    #[arg(long, value_name = "TEXT")]
    after: Option<String>,
    /// Maximum number of candidates
    #[arg(long, value_name = "N", value_parser = parse_limit)]
    limit: Option<usize>,
}

#[derive(Args)]
struct ConvertArgs {
    #[command(flatten)]
    connection: ConnectionArgs,
    #[command(flatten)]
    query: QueryArgs,
    /// Pretty-print JSON output
    #[arg(long)]
    pretty: bool,
    /// Text to convert; multiple arguments are joined with spaces
    #[arg(value_name = "INPUT", required = true, num_args = 1..)]
    input: Vec<String>,
}

#[derive(Args)]
struct ReplArgs {
    #[command(flatten)]
    connection: ConnectionArgs,
    #[command(flatten)]
    query: QueryArgs,
}

impl From<QueryArgs> for QueryOptions {
    fn from(args: QueryArgs) -> Self {
        Self {
            source_language: args.source_language,
            target_language: args.target_language,
            before: args.before,
            after: args.after,
            limit: args.limit,
        }
    }
}

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(err) => return report_cli_error(err),
    };
    execute(cli.into_command())
}

fn report_cli_error(err: clap::Error) -> ExitCode {
    match err.kind() {
        ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => {
            if err.print().is_err() {
                return ExitCode::FAILURE;
            }
            ExitCode::SUCCESS
        }
        _ => {
            let rendered: String = err
                .to_string()
                .split_inclusive('\n')
                .map(|line| match line.strip_prefix("Usage:") {
                    Some(rest) => format!("usage:{rest}"),
                    None => line.to_string(),
                })
                .collect();
            eprint!("{rendered}");
            if !rendered.ends_with('\n') {
                eprintln!();
            }
            ExitCode::from(2)
        }
    }
}

impl Cli {
    fn into_command(self) -> Command {
        match self.command {
            CliCommand::Serve(args) => Command::Serve(ServerConfig {
                socket_path: args.socket,
                db_path: args.db,
                dictionary_path: args.dictionary,
                workers: args.workers.unwrap_or_else(default_workers),
            }),
            CliCommand::BuildDictionary(args) => Command::BuildDictionary {
                source: args.source,
                output: args.output,
            },
            CliCommand::Convert(args) => Command::Convert(ConvertOptions {
                input: args.input,
                query: args.query.into(),
                temporary: args.connection.temporary,
                dictionary: args.connection.dictionary,
                socket: args.connection.socket,
                pretty: args.pretty,
            }),
            CliCommand::Repl(args) => Command::Repl(ReplOptions {
                query: args.query.into(),
                temporary: args.connection.temporary,
                dictionary: args.connection.dictionary,
                socket: args.connection.socket,
            }),
            CliCommand::Completions(args) => Command::Completions(args.shell),
        }
    }
}

fn default_workers() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .min(8)
}

fn parse_workers(value: &str) -> Result<usize, String> {
    let workers = value
        .parse::<usize>()
        .map_err(|_| "--workers must be a positive integer".to_string())?;
    if workers == 0 {
        return Err("--workers must be at least 1".to_string());
    }
    Ok(workers)
}

fn parse_limit(value: &str) -> Result<usize, String> {
    value
        .parse::<usize>()
        .map_err(|_| "--limit must be a non-negative integer".to_string())
}

fn execute(command: Command) -> ExitCode {
    match command {
        Command::Serve(config) => match serve(config) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("riqi: {err:#}");
                ExitCode::FAILURE
            }
        },
        Command::BuildDictionary { source, output } => {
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
        Command::Convert(options) => match run_convert(&options) {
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
        Command::Repl(options) => match run_repl(&options) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("riqi: {err:#}");
                ExitCode::from(2)
            }
        },
        Command::Completions(shell) => {
            let mut command = Cli::command();
            generate(shell, &mut command, "riqi", &mut std::io::stdout());
            ExitCode::SUCCESS
        }
    }
}
