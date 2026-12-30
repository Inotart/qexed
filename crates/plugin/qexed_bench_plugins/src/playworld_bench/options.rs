//! `qexed-bench-playworld` 命令行参数（风格对齐 `qexed_bench`）。

use std::env;
use std::process;

#[derive(Debug, Clone)]
pub struct Options {
    pub scenarios: Vec<String>,
    pub players: Vec<usize>,
    pub players_set: bool,
    pub entities: Vec<usize>,
    pub entities_set: bool,
    pub chunks: Vec<usize>,
    pub chunks_set: bool,
    pub ticks: u64,
    pub ticks_set: bool,
    pub edits: usize,
    pub count: usize,
    pub iterations: usize,
    pub warmup: usize,
    pub view_radius: i32,
    pub view_radius_set: bool,
    pub latency_ms: u64,
    pub error_every: u64,
    pub vanilla: bool,
    /// 入服时将玩家分散到不同区块（验证兴趣管理/追踪距离裁剪）。
    pub spread: bool,
    /// play-tick/active-play 并行连接 worker 数（默认 min(可用核数,8)；--workers 1 为单线程对照）。
    pub workers: usize,
    /// 跳过区块预热，保留冷启动单 tick 峰值对照（默认 false）。
    pub cold_start: bool,
    pub json: bool,
    pub strict: bool,
    pub out: Option<String>,
    pub seed: i64,
    pub argv: Vec<String>,
}

fn parse_list<T: std::str::FromStr>(raw: &str, arg: &str) -> Vec<T> {
    raw.split(',')
        .map(|item| {
            item.trim().parse::<T>().unwrap_or_else(|_| {
                qexed_log::stderr_line(&format!("invalid list value `{item}` for {arg}"));
                process::exit(2);
            })
        })
        .collect()
}

impl Options {
    pub fn parse() -> Self {
        let args: Vec<String> = env::args().collect();
        let mut options = Self {
            scenarios: vec!["all".to_string()],
            players: vec![1, 4],
            players_set: false,
            entities: vec![100, 1000],
            entities_set: false,
            chunks: vec![1, 10, 100],
            chunks_set: false,
            ticks: 600,
            ticks_set: false,
            edits: 10_000,
            count: 64,
            iterations: 100,
            warmup: 5,
            view_radius: 3,
            view_radius_set: false,
            latency_ms: 0,
            error_every: 0,
            vanilla: false,
            spread: false,
            workers: std::thread::available_parallelism().map_or(1, |n| n.get().min(8)),
            cold_start: false,
            json: false,
            strict: false,
            out: None,
            seed: env::var("QEXED_WORLD_SEED")
                .ok()
                .and_then(|raw| raw.trim().parse::<i64>().ok())
                .unwrap_or(12345),
            argv: args.clone(),
        };
        let mut i = 1;
        while i < args.len() {
            let arg = args[i].as_str();
            match arg {
                "--strict" => options.strict = true,
                "--json" => options.json = true,
                "--players" => {
                    options.players = value(&args, &mut i, arg, parse_list::<usize>);
                    options.players_set = true;
                }
                "--entities" => {
                    options.entities = value(&args, &mut i, arg, parse_list::<usize>);
                    options.entities_set = true;
                }
                "--chunks" => {
                    options.chunks = value(&args, &mut i, arg, parse_list::<usize>);
                    options.chunks_set = true;
                }
                "--ticks" => {
                    options.ticks = value(&args, &mut i, arg, |raw, _| {
                        raw.parse::<u64>().unwrap_or_else(|_| {
                            qexed_log::stderr_line("invalid value for --ticks");
                            process::exit(2);
                        })
                    });
                    options.ticks_set = true;
                }
                "--edits" => options.edits = value(&args, &mut i, arg, parse_usize),
                "--count" => options.count = value(&args, &mut i, arg, parse_usize),
                "--iterations" => options.iterations = value(&args, &mut i, arg, parse_usize),
                "--warmup" => options.warmup = value(&args, &mut i, arg, parse_usize),
                "--view-radius" => {
                    options.view_radius = value(&args, &mut i, arg, |raw, _| {
                        raw.parse::<i32>().unwrap_or_else(|_| {
                            qexed_log::stderr_line("invalid value for --view-radius");
                            process::exit(2);
                        })
                    });
                    options.view_radius_set = true;
                }
                "--latency-ms" => options.latency_ms = value(&args, &mut i, arg, parse_u64),
                "--error-every" => options.error_every = value(&args, &mut i, arg, parse_u64),
                "--vanilla" => options.vanilla = true,
                "--spread" => options.spread = true,
                "--workers" => options.workers = value(&args, &mut i, arg, parse_usize).max(1),
                "--cold-start" => options.cold_start = true,
                "--out" => {
                    i += 1;
                    options.out = Some(args.get(i).cloned().unwrap_or_else(|| {
                        qexed_log::stderr_line("missing value for --out");
                        process::exit(2);
                    }));
                }
                _ if !arg.starts_with('-') => {
                    options.scenarios = parse_list::<String>(arg, arg);
                }
                _ => {
                    qexed_log::stderr_line(&format!("unknown option: {arg}"));
                    process::exit(2);
                }
            }
            i += 1;
        }
        if options.scenarios.is_empty() {
            options.scenarios.push("all".to_string());
        }
        options
    }

    pub fn scenario_ticks(&self, default: u64) -> u64 {
        if self.ticks_set {
            self.ticks
        } else {
            default
        }
    }

    pub fn scenario_players(&self, default: &[usize]) -> Vec<usize> {
        if self.players_set {
            self.players.clone()
        } else {
            default.to_vec()
        }
    }
}

fn parse_usize(raw: &str, _arg: &str) -> usize {
    raw.parse::<usize>().unwrap_or_else(|_| {
        qexed_log::stderr_line(&format!("invalid unsigned integer `{raw}`"));
        process::exit(2);
    })
}

fn parse_u64(raw: &str, _arg: &str) -> u64 {
    raw.parse::<u64>().unwrap_or_else(|_| {
        qexed_log::stderr_line(&format!("invalid unsigned integer `{raw}`"));
        process::exit(2);
    })
}

fn value<T>(args: &[String], index: &mut usize, arg: &str, parse: impl Fn(&str, &str) -> T) -> T {
    *index += 1;
    let raw = args.get(*index).unwrap_or_else(|| {
        qexed_log::stderr_line(&format!("missing value for {arg}"));
        process::exit(2);
    });
    parse(raw, arg)
}
