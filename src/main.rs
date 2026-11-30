use std::{
    env,
    io::{self, Write},
    path::Path,
    process::{Command, ExitCode, Stdio},
    sync::LazyLock,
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

fn print_tasks(tasks: &[Task]) {
    println!("Commands: ");
    for (index, task) in tasks.iter().enumerate() {
        println!(
            " {}. {}: {} {}",
            index + 1,
            task.name,
            task.program,
            task.args.join(" ")
        );
    }
}

fn select_task(tasks: &[Task]) -> io::Result<Option<usize>> {
    if tasks.is_empty() {
        println!("No task available.");
        return Ok(None);
    }

    print_tasks(tasks);

    loop {
        print!("Select a task (1-{}), or q to quit: ", tasks.len());
        io::stdout().flush()?;

        let mut input = String::new();

        if io::stdin().read_line(&mut input)? == 0 {
            println!();
            return Ok(None);
        }

        let input = input.trim();

        if input.eq_ignore_ascii_case("q") {
            return Ok(None);
        }

        match input.parse::<usize>() {
            Ok(number) if (1..=tasks.len()).contains(&number) => {
                return Ok(Some(number - 1));
            }
            _ => println!("Please enter a valid task number, or q to quit."),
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
    let detection = detect_project(&directory)?;

    println!("Current Directory: {}", directory.display());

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
        Detection::Both => println!("Both detected"),
        Detection::Unsupported => println!("Unsupported directory"),
    }

    Ok(ExitCode::SUCCESS)
}
