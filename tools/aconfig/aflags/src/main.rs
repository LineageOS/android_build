/*
 * Copyright (C) 2024 The Android Open Source Project
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *      http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

//! `aflags` is a device binary to read and write aconfig flags.
// This binary has been replaced by the updatable `aflags` binary.

use std::env;
use std::io::Write;
use std::os::unix::process::CommandExt;
use std::process::{Command as OsCommand, Stdio};

use anyhow::Result;

fn init_logger() {
    #[cfg(target_os = "android")]
    android_logger::init_once(
        android_logger::Config::default()
            .with_tag("aflags_wrapper")
            .with_max_level(log::LevelFilter::Info),
    );
}

fn safe_write_stdout(content: &str) {
    let mut stdout = std::io::stdout();
    if let Err(e) = writeln!(stdout, "{content}") {
        if e.kind() == std::io::ErrorKind::BrokenPipe {
            #[cfg(target_os = "android")]
            log::warn!("stdout broken pipe");
        } else {
            #[cfg(target_os = "android")]
            log::error!("failed to write to stdout: {e}");

            let _ = writeln!(std::io::stderr(), "failed to write to stdout: {e}");
            std::process::exit(1);
        }
    }
}

fn safe_write_stderr(content: &str) {
    let mut stderr = std::io::stderr();
    if let Err(e) = writeln!(stderr, "{content}") {
        if e.kind() == std::io::ErrorKind::BrokenPipe {
            #[cfg(target_os = "android")]
            log::warn!("stderr broken pipe: {content}");
        } else {
            #[cfg(target_os = "android")]
            log::error!("failed to write to stderr: {e}. Original content: {content}");

            let _ = writeln!(
                std::io::stderr(),
                "failed to write to stderr: {e}. Original content: {content}"
            );
        }
    }
}

fn invoke_updatable_aflags() {
    let updatable_command = "/apex/com.android.configinfrastructure/bin/aflags_updatable";

    let args: Vec<String> = env::args().collect();
    let default_command_args = ["--help".to_string()];
    let command_args = if args.len() >= 2 { &args[1..] } else { &default_command_args };

    let mut child = OsCommand::new(updatable_command);
    for arg in command_args {
        child.arg(arg);
    }

    if aconfig_flags::auto_generated::exec_to_invoke_aflags() {
        let err = child.exec();
        safe_write_stderr(&format!("failed to exec child: {err}"));
        std::process::exit(1);
    } else {
        let output = child
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("failed to execute child")
            .wait_with_output()
            .expect("failed to execute command");

        let output_str = String::from_utf8_lossy(&output.stdout).trim().to_string();
        safe_write_stdout(&output_str);

        if !output.status.success() {
            std::process::exit(output.status.code().unwrap_or(1));
        }
    }
}

fn main() -> Result<()> {
    init_logger();
    invoke_updatable_aflags();
    Ok(())
}
