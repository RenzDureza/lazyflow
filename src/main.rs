use std::{
    env, io,
    path::Path,
    process::{Command, ExitCode, Stdio},
    sync::LazyLock,
};

use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::{
    DefaultTerminal,
    style::{Modifier, Style},
    widgets::{Block, List, ListState},
};

enum Detection {
    Rust,
    Node,
    Both,
    Unsupported,
}

struct Task {
    name: String,
    program: String,
    args: Vec<String>,
}

static CARGO_CMDS: LazyLock<Vec<Task>> = LazyLock::new(|| {
    vec![
        Task {
            name: "Build".to_string(),
            program: "cargo".to_string(),
            args: vec!["build".to_string()],
        },
        Task {
            name: "Run".to_string(),
            program: "cargo".to_string(),
            args: vec!["run".to_string()],
        },
        Task {
            name: "Test".to_string(),
            program: "cargo".to_string(),
            args: vec!["test".to_string()],
        },
        Task {
            name: "Check".to_string(),
            program: "cargo".to_string(),
            args: vec!["check".to_string()],
        },
    ]
});

fn select_task(tasks: &[Task]) -> io::Result<Option<usize>> {
    let items: Vec<String> = tasks
        .iter()
        .map(|task| format!("{}: {} {}", task.name, task.program, task.args.join(" ")))
        .collect();

    select_menu("LazyFlow: Tasks", "Run", &items)
}

fn select_menu(title: &str, action: &str, items: &[String]) -> io::Result<Option<usize>> {
    if items.is_empty() {
        println!("No task available.");
        return Ok(None);
    }

    let mut terminal = match ratatui::try_init() {
        Ok(terminal) => terminal,
        Err(error) => {
            ratatui::restore();
            return Err(error);
        }
    };

    let result = list_item(&mut terminal, items, title, action);
    ratatui::try_restore()?;
    result
}

fn list_item(
    terminal: &mut DefaultTerminal,
    items: &[String],
    title: &str,
    action: &str,
) -> io::Result<Option<usize>> {
    let mut state = ListState::default().with_selected(Some(0));

    loop {
        terminal.draw(|frame| {
            let list = List::new(items.iter().map(|item| item.as_str()))
                .block(
                    Block::bordered()
                        .title(title)
                        .title_bottom(format!(" ↑/↓ : Move | Enter : {action} | q : Quit ")),
                )
                .highlight_style(Style::default().add_modifier(Modifier::REVERSED))
                .highlight_symbol("> ");

            frame.render_stateful_widget(list, frame.area(), &mut state);
        })?;

        if let Event::Key(key) = event::read()? {
            if key.kind != KeyEventKind::Press {
                continue;
            }

            match key.code {
                KeyCode::Char('q') | KeyCode::Esc => return Ok(None),
                KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                    return Ok(None);
                }
                KeyCode::Down => state.select_next(),
                KeyCode::Up => state.select_previous(),
                KeyCode::Enter => return Ok(state.selected()),
                _ => {}
            }
        }
    }
}

fn manifest_is_file(path: &Path) -> std::io::Result<bool> {
    match std::fs::metadata(path) {
        Ok(metadata) => Ok(metadata.is_file()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

fn detect_project(directory: &Path) -> std::io::Result<Detection> {
    let has_cargo = manifest_is_file(&directory.join("Cargo.toml"))?;
    let has_package = manifest_is_file(&directory.join("package.json"))?;

    Ok(match (has_cargo, has_package) {
        (true, false) => Detection::Rust,
        (false, true) => Detection::Node,
        (true, true) => Detection::Both,
        (false, false) => Detection::Unsupported,
    })
}

fn node_tasks(directory: &Path) -> std::io::Result<Vec<Task>> {
    let package_path = directory.join("package.json");
    let package_contents = std::fs::read_to_string(&package_path)?;

    let package: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(&package_contents).map_err(|error| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("Invalid {}: {error}", package_path.display()),
            )
        })?;

    let scripts = match package.get("scripts") {
        None => return Ok(Vec::new()),
        Some(value) => value.as_object().ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "package.json: 'scripts' must be an object",
            )
        })?,
    };

    let mut tasks = Vec::new();

    for (name, command) in scripts {
        if !command.is_string() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("package.json: script `{name} must contain a string"),
            ));
        }

        tasks.push(Task {
            name: name.clone(),
            program: "npm".to_string(),
            args: vec!["run".to_string(), "--".to_string(), name.clone()],
        });
    }

    Ok(tasks)
}

fn run_task(task: &Task, directory: &Path) -> io::Result<ExitCode> {
    println!("Running: {} {}", task.program, task.args.join(" "));
    println!("Directory: {}", directory.display());

    let status = Command::new(&task.program)
        .args(&task.args)
        .current_dir(directory)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
        .map_err(|error| {
            io::Error::new(
                error.kind(),
                format!(
                    "Could not  launch '{}' in '{}': {error}. \
                    Check that the executable is on PATH and the directory is accessible.",
                    task.program,
                    directory.display()
                ),
            )
        })?;

    if status.success() {
        println!("Task completed successfully.");
        Ok(ExitCode::SUCCESS)
    } else {
        eprintln!("Task failed: {status}");
        Ok(ExitCode::FAILURE)
    }
}

fn main() -> std::io::Result<ExitCode> {
    println!("LazyFlow: Project Detection");

    let directory = env::current_dir()?;
    let mut detection = detect_project(&directory)?;

    println!("Current Directory: {}", directory.display());

    loop {
        match detection {
            Detection::Rust => {
                println!("Rust project detected");
                let tasks = CARGO_CMDS.as_slice();

                if let Some(index) = select_task(tasks)? {
                    let task = &tasks[index];

                    return run_task(task, &directory);
                }
            }
            Detection::Node => {
                println!("Node.js project detected");
                let tasks = node_tasks(&directory)?;

                if let Some(index) = select_task(&tasks)? {
                    let task = &tasks[index];

                    return run_task(task, &directory);
                }
            }
            Detection::Both => {
                let choices = vec!["Rust / Cargo".to_string(), "Node.js / npm".to_string()];

                detection = match select_menu(
                    "Both manifests detected — Choose project type",
                    "Choose",
                    &choices,
                )? {
                    Some(0) => Detection::Rust,
                    Some(1) => Detection::Node,
                    _ => return Ok(ExitCode::SUCCESS),
                };
                continue;
            }
            Detection::Unsupported => println!("Unsupported directory"),
        }
        break;
    }

    Ok(ExitCode::SUCCESS)
}
