use std::fs;
use std::process::{Command, Stdio};

fn read(path: &str) -> String {
    fs::read_to_string(path)
        .unwrap_or_default()
        .trim()
        .to_string()
}

fn run(program: &str, args: &[&str]) -> String {
    Command::new(program)
        .args(args)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

// Run optional hardware probes without allowing them to block Deepfetch.
fn run_with_timeout(program: &str, args: &[&str], timeout: std::time::Duration) -> Option<String> {
    let mut child = Command::new(program)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;

    let deadline = std::time::Instant::now() + timeout;

    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let output = child.wait_with_output().ok()?;
                if status.success() {
                    return Some(String::from_utf8_lossy(&output.stdout).trim().to_string());
                }
                return None;
            }
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Ok(None) | Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

use std::cell::RefCell;

thread_local! {
    static PANELS: RefCell<Vec<(String, Vec<String>)>> =
        RefCell::new(Vec::new());
}

fn section(name: &str) {
    PANELS.with(|panels| {
        panels.borrow_mut().push((name.to_string(), Vec::new()));
    });
}

const ENTRY_SEPARATOR: &str = "\u{1f}SORABBYNGO_ENTRY_SEPARATOR";

fn item(label: &str, value: &str) {
    if !value.trim().is_empty() {
        panel_line(format!("{label}: {value}"));
        panel_line(ENTRY_SEPARATOR.to_string());
    }
}

fn ansi(color: &str, value: &str) -> String {
    format!("\x1b[{color}m{value}\x1b[0m")
}

fn percentage_color(percent: u64, high_is_good: bool) -> &'static str {
    if high_is_good {
        if percent >= 80 {
            "1;38;2;80;210;130"
        } else if percent >= 60 {
            "1;38;2;245;195;70"
        } else {
            "1;38;2;245;95;95"
        }
    } else if percent <= 50 {
        "1;38;2;80;210;130"
    } else if percent <= 75 {
        "1;38;2;245;195;70"
    } else {
        "1;38;2;245;95;95"
    }
}

fn colorize_percentages(value: &str, high_is_good: bool) -> String {
    let mut output = String::with_capacity(value.len() + 32);
    let mut cursor = 0;

    for (index, character) in value.char_indices() {
        if character != '%' {
            continue;
        }

        let prefix = &value[..index];
        let digits_start = prefix
            .rfind(|c: char| !c.is_ascii_digit() && c != '.')
            .map(|position| position + 1)
            .unwrap_or(0);

        let number = &value[digits_start..index];
        let parsed = number.parse::<f64>().ok();

        if let Some(percent) = parsed {
            if digits_start < cursor {
                continue;
            }

            output.push_str(&value[cursor..digits_start]);
            let color = percentage_color(percent.round() as u64, high_is_good);
            output.push_str(&ansi(color, &value[digits_start..=index]));
            cursor = index + character.len_utf8();
        }
    }

    output.push_str(&value[cursor..]);
    output
}

fn colorize_panel_line(line: &str) -> String {
    const BLUE: &str = "1;38;2;90;165;255";
    const GREEN: &str = "1;38;2;80;210;130";

    let Some((label, value)) = line.split_once(": ") else {
        return line.replace('·', &ansi(GREEN, "·"));
    };

    let lower = label.to_ascii_lowercase();
    let is_usage = lower.contains("ram")
        || lower.contains("memory")
        || lower.contains("swap")
        || lower.starts_with("disk (");

    let is_battery = lower.contains("battery") || lower.contains("capacity");
    let is_health = lower.contains("health");

    let mut colored_value = if is_usage {
        colorize_percentages(value, false)
    } else if is_battery || is_health {
        colorize_percentages(value, true)
    } else {
        value.to_string()
    };

    for status in ["Charging", "Full", "AC connected"] {
        colored_value = colored_value.replace(status, &ansi(GREEN, status));
    }

    colored_value = colored_value.replace('·', &ansi(GREEN, "·"));

    format!("{}: {}", ansi(BLUE, label), colored_value)
}

fn panel_line(line: String) {
    PANELS.with(|panels| {
        if let Some((_, lines)) = panels.borrow_mut().last_mut() {
            lines.push(line);
        }
    });
}

fn wrap_panel_line(line: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let (prefix, value) = match line.split_once(": ") {
        Some((prefix, value)) => (Some(prefix), value),
        None => (None, line),
    };

    let first_prefix = prefix.map(|label| format!("{label}: ")).unwrap_or_default();
    let continuation = prefix
        .map(|label| " ".repeat((label.chars().count() + 2).min(width.saturating_sub(1))))
        .unwrap_or_default();

    let mut result = Vec::new();
    let mut current = first_prefix;

    for word in value.split_whitespace() {
        let separator = usize::from(!current.is_empty() && !current.ends_with(' '));

        if current.chars().count() + separator + word.chars().count() <= width {
            if separator == 1 {
                current.push(' ');
            }
            current.push_str(word);
            continue;
        }

        if !current.trim().is_empty() {
            result.push(std::mem::take(&mut current));
            current = continuation.clone();
        }

        let mut remaining = word;

        while !remaining.is_empty() {
            let separator = usize::from(!current.is_empty() && !current.ends_with(' '));
            let available = width.saturating_sub(current.chars().count() + separator);

            if remaining.chars().count() <= available {
                if separator == 1 {
                    current.push(' ');
                }
                current.push_str(remaining);
                break;
            }

            if available == 0 {
                if !current.trim().is_empty() {
                    result.push(std::mem::take(&mut current));
                    current = continuation.clone();
                    continue;
                }

                let chunk: String = remaining.chars().take(width).collect();
                let consumed = chunk.len();
                result.push(chunk);
                remaining = &remaining[consumed..];
                continue;
            }

            let chunk: String = remaining.chars().take(available).collect();
            let consumed = chunk.len();
            current.push_str(&chunk);
            result.push(std::mem::take(&mut current));
            current = continuation.clone();
            remaining = &remaining[consumed..];
        }
    }

    if !current.trim().is_empty() {
        result.push(current);
    }

    if result.is_empty() {
        result.push(String::new());
    }

    result
}

fn wrap_panel_entries(lines: Vec<String>, width: usize) -> Vec<String> {
    let mut rows = Vec::new();

    for line in lines {
        if line == ENTRY_SEPARATOR {
            if !rows.is_empty() && rows.last().map(String::as_str) != Some(ENTRY_SEPARATOR) {
                rows.push(ENTRY_SEPARATOR.to_string());
            }
        } else {
            rows.extend(wrap_panel_line(&line, width));
        }
    }

    while rows.last().map(String::as_str) == Some(ENTRY_SEPARATOR) {
        rows.pop();
    }

    rows
}

fn render_panel_block(title: &str, rows: &[String], panel_width: usize) -> Vec<String> {
    let inner_width = panel_width.saturating_sub(2);
    let mut output = Vec::new();

    output.push(ansi(
        "1;38;2;80;210;130",
        &format!("{title:<width$}", width = panel_width),
    ));
    output.push(format!("┌{}┐", "─".repeat(inner_width)));

    for row in rows {
        if row == ENTRY_SEPARATOR {
            output.push(format!(
                "│{}│",
                ansi("38;2;190;190;190", &"─".repeat(inner_width))
            ));
        } else {
            let padded = format!("{row:<width$}", width = inner_width);
            output.push(format!("│{}│", colorize_panel_line(&padded)));
        }
    }

    output.push(format!("└{}┘", "─".repeat(inner_width)));
    output
}

fn panel_natural_width(title: &str, lines: &[String], max_width: usize) -> usize {
    let content_width = lines
        .iter()
        .filter(|line| line.as_str() != ENTRY_SEPARATOR)
        .map(|line| line.chars().count())
        .max()
        .unwrap_or(0);

    title
        .chars()
        .count()
        .max(content_width)
        .saturating_add(2)
        .clamp(26, max_width)
}

fn render_panels(logo: Option<(Vec<String>, usize)>) {
    let terminal_width = std::env::var("COLUMNS")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .or_else(|| {
            std::process::Command::new("stty")
                .arg("size")
                .output()
                .ok()
                .filter(|output| output.status.success())
                .and_then(|output| {
                    String::from_utf8_lossy(&output.stdout)
                        .split_whitespace()
                        .nth(1)
                        .and_then(|width| width.parse::<usize>().ok())
                })
        })
        .unwrap_or(100)
        .clamp(38, 300);

    let mut panels = PANELS.with(|panels| std::mem::take(&mut *panels.borrow_mut()));

    // The logo and SYSTEM panel together occupy the full terminal row.
    if let Some((logo_lines, logo_width)) = logo {
        if let Some((title, lines)) = panels.first().cloned() {
            let gap = 3;
            let available = terminal_width.saturating_sub(logo_width + gap);

            if available >= 26 {
                panels.remove(0);

                let system_rows = wrap_panel_entries(lines, available.saturating_sub(2));
                let system_block = render_panel_block(&title, &system_rows, available);
                let height = logo_lines.len().max(system_block.len());

                for row in 0..height {
                    if let Some(logo_line) = logo_lines.get(row) {
                        print!("{logo_line}");
                    } else {
                        print!("{:width$}", "", width = logo_width);
                    }

                    print!("{:gap$}", "", gap = gap);

                    if let Some(system_line) = system_block.get(row) {
                        print!("{system_line}");
                    }

                    println!();
                }

                println!();
            } else {
                for line in logo_lines {
                    println!("{line}");
                }
                println!();

                let system_rows = wrap_panel_entries(lines, terminal_width.saturating_sub(2));
                let block = render_panel_block(&title, &system_rows, terminal_width);
                for line in block {
                    println!("{line}");
                }
                println!();
            }
        } else {
            for line in logo_lines {
                println!("{line}");
            }
            println!();
        }
    }

    let columns = if terminal_width >= 80 { 2 } else { 1 };
    let gap = 4;

    for group in panels.chunks(columns) {
        let available = terminal_width.saturating_sub(gap * group.len().saturating_sub(1));

        // Allocate the whole row. Content influences the proportions, but
        // neither panel can consume the entire row and starve its neighbour.
        let widths: Vec<usize> = if group.len() == 1 {
            vec![available]
        } else {
            let is_hardware_network = group[0].0.eq_ignore_ascii_case("HARDWARE")
                && group[1].0.eq_ignore_ascii_case("NETWORK");

            let first_share = if is_hardware_network {
                0.60
            } else {
                let first = panel_natural_width(&group[0].0, &group[0].1, available);
                let second = panel_natural_width(&group[1].0, &group[1].1, available);
                (first as f64 / (first + second).max(1) as f64).clamp(0.35, 0.65)
            };

            let first_width = ((available as f64 * first_share).round() as usize).clamp(
                26.min(available),
                available.saturating_sub(26).max(26.min(available)),
            );
            vec![first_width, available - first_width]
        };

        let rendered: Vec<Vec<String>> = group
            .iter()
            .zip(widths.iter())
            .map(|((_, lines), width)| wrap_panel_entries(lines.clone(), width.saturating_sub(2)))
            .collect();

        let height = rendered.iter().map(Vec::len).max().unwrap_or(0);

        for (index, (title, _)) in group.iter().enumerate() {
            print!(
                "{}",
                ansi(
                    "1;38;2;80;210;130",
                    &format!("{title:<width$}", width = widths[index])
                )
            );

            if index + 1 < group.len() {
                print!("{:gap$}", "", gap = gap);
            }
        }
        println!();

        for (index, width) in widths.iter().enumerate() {
            print!("┌{}┐", "─".repeat(width.saturating_sub(2)));
            if index + 1 < group.len() {
                print!("{:gap$}", "", gap = gap);
            }
        }
        println!();

        for row in 0..height {
            for (index, rows) in rendered.iter().enumerate() {
                let inner_width = widths[index].saturating_sub(2);
                let content = rows.get(row).map(String::as_str).unwrap_or("");

                if content == ENTRY_SEPARATOR {
                    print!("│{}│", ansi("38;2;190;190;190", &"─".repeat(inner_width)));
                } else {
                    let padded = format!("{content:<width$}", width = inner_width);
                    print!("│{}│", colorize_panel_line(&padded));
                }

                if index + 1 < group.len() {
                    print!("{:gap$}", "", gap = gap);
                }
            }
            println!();
        }

        for (index, width) in widths.iter().enumerate() {
            print!("└{}┘", "─".repeat(width.saturating_sub(2)));
            if index + 1 < group.len() {
                print!("{:gap$}", "", gap = gap);
            }
        }
        println!("\n");
    }
}

fn first_line(value: &str) -> String {
    value.lines().next().unwrap_or("").trim().to_string()
}

fn cpu_info() {
    section("PROCESSOR");
    let cpu = read("/proc/cpuinfo");
    let model = cpu
        .lines()
        .find(|l| l.starts_with("model name"))
        .and_then(|l| l.split_once(':'))
        .map(|(_, v)| v.trim().to_string())
        .unwrap_or_default();

    let processor_ids: Vec<usize> = cpu
        .lines()
        .filter(|line| line.starts_with("processor"))
        .filter_map(|line| line.split_once(':')?.1.trim().parse().ok())
        .collect();
    let threads = processor_ids.len();

    let mut packages = std::collections::HashSet::new();
    let mut cores = std::collections::HashSet::new();

    for processor_id in &processor_ids {
        let topology = format!("/sys/devices/system/cpu/cpu{processor_id}/topology");
        let package = read(&format!("{topology}/physical_package_id"));
        let core = read(&format!("{topology}/core_id"));

        if let (Ok(package_id), Ok(core_id)) = (
            package.trim().parse::<usize>(),
            core.trim().parse::<usize>(),
        ) {
            packages.insert(package_id);
            cores.insert((package_id, core_id));
        }
    }

    let virtualization = run("systemd-detect-virt", &[]);
    let is_virtual = !virtualization.is_empty() && virtualization != "none";

    item("Model", &model);
    if is_virtual {
        item("Virtualization", &virtualization);
        item("Virtual CPUs (vCPUs)", &threads.to_string());
        item(
            "Virtual CPU packages",
            &if packages.is_empty() {
                "Not reported".into()
            } else {
                packages.len().to_string()
            },
        );
        item(
            "Virtual cores",
            &if cores.is_empty() {
                "Not reported".into()
            } else {
                cores.len().to_string()
            },
        );
    } else {
        item(
            "CPU packages",
            &if packages.is_empty() {
                "Not reported".into()
            } else {
                packages.len().to_string()
            },
        );
        item(
            "Cores",
            &if cores.is_empty() {
                "Not reported".into()
            } else {
                cores.len().to_string()
            },
        );
        item("Logical CPUs", &threads.to_string());
    }

    let cache = cpu
        .lines()
        .find(|l| l.starts_with("cache size"))
        .and_then(|l| l.split_once(':'))
        .map(|(_, v)| v.trim().to_string())
        .unwrap_or_default();
    item("Cache", &cache);
}

fn memory_info() {
    section("MEMORY");
    let mem = read("/proc/meminfo");

    let get_kb = |key: &str| -> u64 {
        mem.lines()
            .find(|line| line.starts_with(key))
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|value| value.parse().ok())
            .unwrap_or(0)
    };

    let total = get_kb("MemTotal:");
    let available = get_kb("MemAvailable:");
    let used = total.saturating_sub(available);
    let percent = if total > 0 { used * 100 / total } else { 0 };

    item(
        "RAM",
        &format!(
            "{:.2} / {:.2} GiB used ({percent}%)",
            used as f64 / 1_048_576.0,
            total as f64 / 1_048_576.0
        ),
    );
    item(
        "Available RAM",
        &format!("{:.2} GiB", available as f64 / 1_048_576.0),
    );

    let swap_total = get_kb("SwapTotal:");
    let swap_free = get_kb("SwapFree:");
    let swap_used = swap_total.saturating_sub(swap_free);
    let swap_percent = if swap_total > 0 {
        swap_used * 100 / swap_total
    } else {
        0
    };

    if swap_total > 0 {
        item(
            "Swap",
            &format!(
                "{:.2} / {:.2} GiB used ({swap_percent}%)",
                swap_used as f64 / 1_048_576.0,
                swap_total as f64 / 1_048_576.0
            ),
        );
    } else {
        item("Swap", "Not configured");
    }
}

fn graphics_info() {
    section("GRAPHICS");

    let mut found = false;

    if let Ok(entries) = fs::read_dir("/sys/class/drm") {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();

            if !name.starts_with("card") || name.contains('-') {
                continue;
            }

            let device = entry.path().join("device");
            if !device.exists() {
                continue;
            }

            let bdf = fs::canonicalize(&device)
                .ok()
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
                .unwrap_or_default();

            let pci = if !bdf.is_empty() {
                run("lspci", &["-s", &bdf, "-nn"])
            } else {
                String::new()
            };

            let description = pci
                .split_once("]: ")
                .map(|(_, v)| v.trim().to_string())
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| {
                    let vendor = read(device.join("vendor").to_str().unwrap_or(""));
                    let product = read(device.join("device").to_str().unwrap_or(""));
                    format!("PCI device {vendor}:{product}")
                });

            let driver = fs::read_link(device.join("driver"))
                .ok()
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
                .unwrap_or_else(|| "Unknown".into());

            panel_line(format!("GPU               {description}"));
            item("PCI address", &bdf);
            item("Driver", &driver);

            for key in ["mem_info_vram_total", "vram_total"] {
                let value = read(device.join(key).to_str().unwrap_or(""));
                if let Ok(bytes) = value.parse::<u64>() {
                    if bytes > 0 {
                        item(
                            "VRAM total",
                            &format!("{:.2} GiB", bytes as f64 / 1_073_741_824.0),
                        );
                        let used = read(device.join("mem_info_vram_used").to_str().unwrap_or(""));
                        if let Ok(used) = used.parse::<u64>() {
                            item(
                                "VRAM used",
                                &format!("{:.2} GiB", used as f64 / 1_073_741_824.0),
                            );
                        }
                        break;
                    }
                }
            }

            found = true;
        }
    }

    if !found {
        item("GPU", "No DRM graphics device detected");
    }

    let vulkan = run("vulkaninfo", &["--summary"]);
    if !vulkan.is_empty() {
        let version = vulkan
            .lines()
            .find(|l| l.contains("Vulkan Instance Version"))
            .unwrap_or("");
        item("Vulkan", version.trim());
    }

    let gl = run("glxinfo", &["-B"]);
    if !gl.is_empty() {
        let renderer = gl
            .lines()
            .find(|l| l.contains("OpenGL renderer string"))
            .unwrap_or("");
        item("OpenGL", renderer.split(':').nth(1).unwrap_or("").trim());
    }

    let nvidia = run(
        "nvidia-smi",
        &[
            "--query-gpu=name,memory.total,memory.used,driver_version",
            "--format=csv,noheader",
        ],
    );

    if !nvidia.is_empty() {
        for line in nvidia.lines() {
            item("NVIDIA details", line.trim());
        }
    }
}

fn edid_manufacturer(edid: &[u8]) -> Option<String> {
    if edid.len() < 12 {
        return None;
    }

    let code = u16::from_be_bytes([edid[8], edid[9]]);
    let mut name = String::new();

    for shift in [10, 5, 0] {
        let letter = ((code >> shift) & 0x1f) as u8;
        if !(1..=26).contains(&letter) {
            return None;
        }
        name.push((b'A' + letter - 1) as char);
    }

    Some(name)
}

fn edid_monitor_name(edid: &[u8]) -> Option<String> {
    if edid.len() < 128 {
        return None;
    }

    for descriptor in edid[54..126].chunks_exact(18) {
        if descriptor[0..5] == [0, 0, 0, 0xfc] {
            let name = String::from_utf8_lossy(&descriptor[5..18])
                .trim_matches(char::from(0))
                .trim()
                .to_string();

            if !name.is_empty() {
                return Some(name);
            }
        }
    }

    None
}

fn display_resolution(connector: &std::path::Path) -> String {
    std::fs::read_to_string(connector.join("modes"))
        .ok()
        .and_then(|m| m.lines().next().map(str::trim).map(str::to_string))
        .unwrap_or_else(|| "Resolution unavailable".to_string())
}

fn display_info() {
    section("DISPLAYS");

    let drm = std::path::Path::new("/sys/class/drm");
    let entries = match std::fs::read_dir(drm) {
        Ok(entries) => entries,
        Err(_) => {
            item("Displays", "DRM display information unavailable");
            return;
        }
    };

    let mut internal_count = 0usize;
    let mut external_count = 0usize;
    let mut virtual_count = 0usize;

    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();

        if !name.starts_with("card") || !name.contains('-') {
            continue;
        }

        let status = std::fs::read_to_string(path.join("status")).unwrap_or_default();
        if status.trim() != "connected" {
            continue;
        }

        let card = name.split('-').next().unwrap_or("");
        let device = std::path::Path::new("/sys/class/drm")
            .join(card)
            .join("device");
        let vendor = read(device.join("vendor").to_str().unwrap_or(""));
        let pci_device = read(device.join("device").to_str().unwrap_or(""));
        let driver = std::fs::read_link(device.join("driver"))
            .ok()
            .and_then(|target| target.file_name().map(|v| v.to_string_lossy().to_string()))
            .unwrap_or_default();

        let is_virtual = matches!(vendor.trim(), "0x1af4" | "0x15ad" | "0x1b36" | "0x80ee")
            || matches!(
                driver.as_str(),
                "virtio-pci"
                    | "virtio_gpu"
                    | "vmwgfx"
                    | "qxl"
                    | "bochs-drm"
                    | "vboxvideo"
                    | "hyperv_drm"
            );

        let connector = name
            .split_once('-')
            .map(|(_, value)| value.to_string())
            .unwrap_or_else(|| name.clone());
        let lower = connector.to_ascii_lowercase();
        let is_internal =
            lower.starts_with("edp") || lower.starts_with("lvds") || lower.starts_with("dsi");

        let edid_path = path.join("edid");
        let edid = std::fs::read(&edid_path).unwrap_or_default();
        let resolution = display_resolution(&path);

        println!();
        if is_virtual {
            virtual_count += 1;
            item("Display type", "Virtual display");
            item("Display adapter", &format!("{vendor}:{pci_device}"));
            item(
                "Graphics driver",
                if driver.is_empty() {
                    "Unknown"
                } else {
                    &driver
                },
            );
            item(
                "Monitor",
                "Virtual output; physical monitor identity not established",
            );
            item("Resolution", &resolution);
            item("Virtual connector", &connector);
            item("DRM device", &name);
        } else {
            if is_internal {
                internal_count += 1;
            } else {
                external_count += 1;
            }

            let manufacturer = edid_manufacturer(&edid);
            let monitor_name = edid_monitor_name(&edid);
            let identity = match (manufacturer, monitor_name) {
                (Some(maker), Some(model)) => format!("{maker} {model}"),
                (Some(maker), None) => maker,
                (None, Some(model)) => model,
                (None, None) => "Monitor identity unavailable from EDID".to_string(),
            };

            item(
                "Display type",
                if is_internal {
                    "Built-in panel"
                } else {
                    "External monitor"
                },
            );
            item("Monitor", &identity);
            item("Resolution", &resolution);
            item("Connector", &connector);
            item("DRM device", &name);

            if edid_path.exists() {
                let decoded = run("edid-decode", &[edid_path.to_str().unwrap_or("")]);
                for line in decoded.lines() {
                    let line = line.trim();
                    if line.starts_with("Manufacturer:")
                        || line.starts_with("Display Product Name:")
                        || line.starts_with("Display Product Serial Number:")
                    {
                        if let Some((label, value)) = line.split_once(':') {
                            item(label.trim(), value.trim());
                        }
                    }
                    if line.contains("Hz") && (line.contains("DTD") || line.contains("MHz")) {
                        item("Refresh timing", line);
                    }
                }
            }
        }

        let modes = std::fs::read_to_string(path.join("modes")).unwrap_or_default();
        if !modes.trim().is_empty() {
            item(
                "Available modes",
                &modes.lines().collect::<Vec<_>>().join(", "),
            );
        }
    }

    if internal_count == 0 && virtual_count == 0 {
        item("Built-in", "No connected internal panel detected");
    }
    if external_count == 0 && virtual_count == 0 {
        item("External", "No external monitor connected");
    }
    if internal_count == 0 && external_count == 0 && virtual_count == 0 {
        item("Displays", "No connected DRM display detected");
    }
}

fn parse_lsblk_pairs(line: &str) -> Vec<(String, String)> {
    let chars: Vec<char> = line.chars().collect();
    let mut fields = Vec::new();
    let mut index = 0;

    while index < chars.len() {
        while index < chars.len() && chars[index].is_whitespace() {
            index += 1;
        }

        let key_start = index;
        while index < chars.len() && chars[index] != '=' {
            index += 1;
        }

        if index >= chars.len() {
            break;
        }

        let key: String = chars[key_start..index].iter().collect();
        index += 1;

        let mut value = String::new();

        if index < chars.len() && chars[index] == '"' {
            index += 1;

            while index < chars.len() && chars[index] != '"' {
                if chars[index] == '\\' && index + 1 < chars.len() {
                    index += 1;
                }
                value.push(chars[index]);
                index += 1;
            }

            if index < chars.len() {
                index += 1;
            }
        } else {
            while index < chars.len() && !chars[index].is_whitespace() {
                value.push(chars[index]);
                index += 1;
            }
        }

        fields.push((key, value));
    }

    fields
}

fn storage_device_label(transport: &str, name: &str) -> &'static str {
    match transport.to_ascii_lowercase().as_str() {
        "nvme" => "Internal NVMe SSD",
        "usb" => "USB drive",
        "sata" => "SATA drive",
        "ata" => "ATA drive",
        _ if name.starts_with("nvme") => "Internal NVMe SSD",
        _ => "Physical drive",
    }
}

fn physical_storage_info(compact: bool) {
    section("PHYSICAL STORAGE");

    let output = run(
        "lsblk",
        &[
            "-P",
            "-e7",
            "-o",
            "NAME,MODEL,SIZE,TYPE,TRAN,FSTYPE,MOUNTPOINT",
        ],
    );

    if output.is_empty() {
        item("Storage", "Physical drive information unavailable");
        return;
    }

    let mut disk_count = 0usize;

    for line in output.lines() {
        let fields = parse_lsblk_pairs(line);
        let get = |key: &str| {
            fields
                .iter()
                .find(|(field, _)| field == key)
                .map(|(_, value)| value.as_str())
                .unwrap_or("")
        };

        let name = get("NAME");
        let model = get("MODEL");
        let size = get("SIZE");
        let device_type = get("TYPE");
        let transport = get("TRAN");
        let filesystem = get("FSTYPE");
        let mount = get("MOUNTPOINT");

        if name.is_empty() {
            continue;
        }

        if device_type == "disk" {
            // zram and other memory-backed devices are not physical drives.
            if name.starts_with("zram") || name.starts_with("loop") || name.starts_with("ram") {
                continue;
            }

            disk_count += 1;

            let label = storage_device_label(transport, name);
            let model = if model.is_empty() {
                "Model unavailable"
            } else {
                model
            };

            item(label, &format!("{model} · {size}"));

            if !compact {
                item("  Device", name);
            }
        } else if !compact && (device_type == "part" || device_type == "crypt") {
            let label = if device_type == "crypt" {
                "  Encrypted volume".to_string()
            } else {
                let number = name
                    .trim_end_matches(|character: char| !character.is_ascii_digit())
                    .chars()
                    .rev()
                    .take_while(|character| character.is_ascii_digit())
                    .collect::<String>()
                    .chars()
                    .rev()
                    .collect::<String>();

                if number.is_empty() {
                    "  Partition".to_string()
                } else {
                    format!("  Partition {number}")
                }
            };

            let filesystem = if filesystem.is_empty() {
                "No filesystem".to_string()
            } else {
                filesystem.to_string()
            };

            let mut details = vec![size.to_string(), filesystem];

            if !mount.is_empty() {
                details.push(mount.to_string());
            }

            item(&label, &details.join(" · "));
        }
    }

    if disk_count == 0 {
        item("Physical drives", "No physical drives detected");
    }
}

fn storage_info() {
    physical_storage_info(false);

    section("FILESYSTEM USAGE");
    let filesystems = filesystem_usage();

    if filesystems.is_empty() {
        item("Disk usage", "Mounted filesystem information unavailable");
    } else {
        for (mount, usage) in filesystems {
            item("Disk", &format!("{mount} · {usage}"));
        }
    }
}

fn network_label(interface: &str) -> &'static str {
    let name = interface.split('@').next().unwrap_or(interface);

    if name == "lo" {
        "Loopback"
    } else if name.starts_with("tailscale") || name.starts_with("tun") {
        "VPN"
    } else if name.starts_with("virbr") {
        "Virtual bridge"
    } else if name.starts_with("vnet") || name.starts_with("tap") {
        "Virtual machine link"
    } else if std::path::Path::new(&format!("/sys/class/net/{name}/wireless")).exists() {
        "Wi-Fi"
    } else if name.starts_with("br") {
        "Network bridge"
    } else if name.starts_with("docker") || name.starts_with("podman") {
        "Container network"
    } else if name.starts_with("en") || name.starts_with("eth") {
        "Ethernet"
    } else {
        match read(&format!("/sys/class/net/{name}/type")).as_str() {
            "1" => "Wired network",
            "512" => "Point-to-point network",
            _ => "Network interface",
        }
    }
}

fn network_info(compact: bool) {
    section("NETWORK");

    let addresses = run("ip", &["-brief", "address"]);

    for line in addresses.lines() {
        let mut fields = line.split_whitespace();
        let Some(interface) = fields.next() else {
            continue;
        };

        if interface == "lo" {
            continue;
        }

        let state = fields.next().unwrap_or("Unknown");
        let addresses: Vec<&str> = fields.collect();
        let name = interface.split('@').next().unwrap_or(interface);
        let label = network_label(interface);

        let address_text = if addresses.is_empty() {
            "No IP address".to_string()
        } else {
            addresses.join(", ")
        };

        item(label, &format!("{state} · {address_text} · {interface}"));

        if !compact {
            let mac = read(&format!("/sys/class/net/{name}/address"));
            let mtu = read(&format!("/sys/class/net/{name}/mtu"));

            if !mac.is_empty() && mac != "00:00:00:00:00:00" {
                item("  MAC address", &mac);
            }
            if !mtu.is_empty() {
                item("  MTU", &mtu);
            }
        }
    }

    let route = run("ip", &["route", "show", "default"]);
    if let Some(line) = route.lines().next() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        let gateway = parts
            .windows(2)
            .find(|pair| pair[0] == "via")
            .map(|pair| pair[1]);
        let device = parts
            .windows(2)
            .find(|pair| pair[0] == "dev")
            .map(|pair| pair[1]);

        if let Some(gateway) = gateway {
            let value = match device {
                Some(device) => format!("{gateway} via {device}"),
                None => gateway.to_string(),
            };
            item("Gateway", &value);
        }
    }

    if !compact {
        let dns = read("/etc/resolv.conf");
        for server in dns
            .lines()
            .filter(|line| line.trim_start().starts_with("nameserver"))
        {
            if let Some((_, address)) = server.trim().split_once(char::is_whitespace) {
                let address = address.trim();
                let value = if address == "127.0.0.53" || address == "127.0.0.1" {
                    format!("{address} (local resolver)")
                } else {
                    address.to_string()
                };
                item("DNS resolver", &value);
            }
        }
    }

    let wifi = run("nmcli", &["-t", "-f", "ACTIVE,SSID", "dev", "wifi"]);
    for line in wifi.lines().filter(|line| line.starts_with("yes:")) {
        if let Some((_, ssid)) = line.split_once(':') {
            item("Wi-Fi network", ssid);
        }
    }
}

fn peripheral_info() {
    section("CONNECTED PERIPHERALS");

    let usb = run("lsusb", &[]);
    let mut usb_count = 0usize;

    for line in usb.lines() {
        let Some((_, description)) = line.split_once(": ID ") else {
            continue;
        };

        // Host controllers and root hubs are not user-connected peripherals.
        if description.contains("Linux Foundation")
            || description.to_ascii_lowercase().contains("root hub")
        {
            continue;
        }

        let description = description.trim();
        let lower = description.to_ascii_lowercase();

        let (label, detail) = if lower.contains("webcam") || lower.contains("camera") {
            ("Integrated webcam", description)
        } else if lower.contains("flash drive")
            || lower.contains("udisk")
            || lower.contains("mass storage")
        {
            ("USB storage", description)
        } else if lower.contains("samsung") || lower.contains("galaxy") {
            ("Samsung Galaxy phone", description)
        } else if lower.contains("keyboard") {
            ("USB keyboard", description)
        } else if lower.contains("mouse") {
            ("USB mouse", description)
        } else if lower.contains("bluetooth") {
            ("Bluetooth adapter", description)
        } else if lower.contains("audio") || lower.contains("headset") {
            ("USB audio device", description)
        } else {
            ("USB device", description)
        };

        item(label, detail);
        usb_count += 1;
    }

    if usb_count == 0 {
        item(
            "USB devices",
            if usb.is_empty() {
                "USB device listing unavailable"
            } else {
                "No external USB devices detected"
            },
        );
    }

    match run_with_timeout(
        "bluetoothctl",
        &["devices", "Connected"],
        std::time::Duration::from_secs(2),
    ) {
        Some(bluetooth) if !bluetooth.is_empty() => {
            for line in bluetooth.lines() {
                let detail = line.strip_prefix("Device ").unwrap_or(line);
                let mut parts = detail.splitn(2, ' ');
                let address = parts.next().unwrap_or("");
                let name = parts.next().unwrap_or("Unknown device");
                item("Bluetooth device", &format!("{name} ({address})"));
            }
        }
        Some(_) => item("Bluetooth", "No connected devices"),
        None => {
            let adapters =
                run_with_timeout("bluetoothctl", &["list"], std::time::Duration::from_secs(2));
            if adapters.as_deref().unwrap_or("").trim().is_empty() {
                item("Bluetooth", "No adapter detected");
            } else {
                item("Bluetooth", "Adapter available · no connected devices");
            }
        }
    }

    let audio = read("/proc/asound/cards");
    let mut audio_count = 0usize;

    for line in audio.lines().filter(|line| line.contains("]:")) {
        let Some((_, description)) = line.split_once("]:") else {
            continue;
        };

        let description = description.trim();
        let name = description.split(" - ").last().unwrap_or(description);

        let label = if description.to_ascii_lowercase().contains("hda-intel")
            || name.to_ascii_lowercase().contains("intel")
        {
            "Intel onboard audio"
        } else {
            "Audio device"
        };

        item(label, name);
        audio_count += 1;
    }

    if audio_count == 0 {
        item("Audio", "No audio devices detected");
    }

    let camera_count = fs::read_dir("/dev")
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("video"))
        .count();

    if camera_count > 0 {
        item(
            "Camera",
            &format!(
                "{} camera interface{} detected",
                camera_count,
                if camera_count == 1 { "" } else { "s" }
            ),
        );
    } else {
        item("Camera", "No camera detected");
    }
}

fn uptime_text() -> String {
    let seconds = read("/proc/uptime")
        .split_whitespace()
        .next()
        .and_then(|v| v.parse::<f64>().ok())
        .unwrap_or(0.0) as u64;

    let days = seconds / 86400;
    let hours = (seconds % 86400) / 3600;
    let minutes = (seconds % 3600) / 60;

    if days > 0 {
        format!("{days}d {hours}h {minutes}m")
    } else if hours > 0 {
        format!("{hours}h {minutes}m")
    } else {
        format!("{minutes}m")
    }
}

fn package_summary() -> String {
    let rpm = run("rpm", &["-qa", "--qf", "%{NAME}\\n"])
        .lines()
        .filter(|line| !line.trim().is_empty())
        .count();

    let flatpak_output = run("flatpak", &["list", "--app", "--columns=application"]);
    let flatpak = flatpak_output
        .lines()
        .filter(|line| !line.trim().is_empty())
        .count();

    let mut counts = Vec::new();

    if rpm > 0 {
        counts.push(format!("{rpm} RPM"));
    }
    if flatpak > 0 {
        counts.push(format!("{flatpak} Flatpak"));
    }

    if counts.is_empty() {
        "Package managers unavailable".to_string()
    } else {
        counts.join(", ")
    }
}

fn shell_summary() -> String {
    let shell = std::env::var("SHELL").unwrap_or_default();
    if shell.is_empty() {
        return "Unknown".to_string();
    }

    let name = std::path::Path::new(&shell)
        .file_name()
        .and_then(|v| v.to_str())
        .unwrap_or(&shell);

    let version = run(name, &["--version"]);
    let version = version.lines().next().unwrap_or("").trim();

    if version.is_empty() {
        name.to_string()
    } else {
        let short = version.strip_prefix("GNU ").unwrap_or(version);
        short.to_string()
    }
}

fn locale_summary() -> String {
    for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(value) = std::env::var(key) {
            if !value.trim().is_empty() {
                return value;
            }
        }
    }
    "Unknown".to_string()
}

fn terminal_summary() -> String {
    if let Ok(value) = std::env::var("TERM_PROGRAM") {
        if !value.trim().is_empty() {
            return value;
        }
    }

    if std::env::var_os("KITTY_WINDOW_ID").is_some() {
        return "Kitty".to_string();
    }
    if std::env::var_os("WEZTERM_PANE").is_some() {
        return "WezTerm".to_string();
    }
    if std::env::var_os("KONSOLE_VERSION").is_some() {
        return "Konsole".to_string();
    }
    if std::env::var_os("GNOME_TERMINAL_SERVICE").is_some() {
        return "GNOME Terminal".to_string();
    }

    // Walk the process ancestry to identify terminal emulators such as Ptyxis.
    let mut pid = std::process::id();
    for _ in 0..8 {
        let comm = read(&format!("/proc/{pid}/comm")).to_ascii_lowercase();

        let terminal = match comm.as_str() {
            "ptyxis" => Some(("Ptyxis", "ptyxis")),
            "gnome-terminal-server" => Some(("GNOME Terminal", "gnome-terminal")),
            "konsole" => Some(("Konsole", "konsole")),
            "kitty" => Some(("Kitty", "kitty")),
            "wezterm-gui" | "wezterm" => Some(("WezTerm", "wezterm")),
            "alacritty" => Some(("Alacritty", "alacritty")),
            "foot" => Some(("Foot", "foot")),
            "tilix" => Some(("Tilix", "tilix")),
            "terminator" => Some(("Terminator", "terminator")),
            "xfce4-terminal" => Some(("XFCE Terminal", "xfce4-terminal")),
            "kgx" => Some(("Console", "kgx")),
            "xterm" => Some(("xterm", "xterm")),
            _ => None,
        };

        if let Some((display_name, command)) = terminal {
            let version = run(command, &["--version"]);
            let first = version.lines().next().unwrap_or("").trim();

            return if first.is_empty() {
                display_name.to_string()
            } else {
                first.to_string()
            };
        }

        let stat = read(&format!("/proc/{pid}/stat"));
        let Some(end) = stat.rfind(')') else {
            break;
        };

        let fields: Vec<&str> = stat[end + 1..].split_whitespace().collect();
        let Some(parent) = fields.get(1).and_then(|v| v.parse::<u32>().ok()) else {
            break;
        };

        if parent == 0 || parent == pid {
            break;
        }
        pid = parent;
    }

    std::env::var("TERM").unwrap_or_else(|_| "Unknown".to_string())
}

fn terminal_font_summary() -> String {
    let font = run(
        "gsettings",
        &["get", "org.gnome.desktop.interface", "monospace-font-name"],
    );

    if font.is_empty() {
        return String::new();
    }

    font.trim_matches('\'').trim_matches('"').to_string()
}

fn desktop_version() -> String {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_ascii_lowercase();

    if desktop.contains("gnome") {
        return run("gnome-shell", &["--version"]);
    }
    if desktop.contains("kde") || desktop.contains("plasma") {
        return run("plasmashell", &["--version"]);
    }

    String::new()
}

fn filesystem_usage() -> Vec<(String, String)> {
    let output = run("df", &["-hPT"]);
    let mut rows: Vec<(String, String, String, String, String, String)> = Vec::new();

    for line in output.lines().skip(1) {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 7 {
            continue;
        }

        let device = fields[0].to_string();
        let filesystem_type = fields[1].to_string();
        let total = fields[2].to_string();
        let used = fields[3].to_string();
        let percent = fields[5].to_string();
        let mount = fields[6..].join(" ");

        rows.push((device, filesystem_type, total, used, percent, mount));
    }

    let excluded_types = [
        "tmpfs",
        "devtmpfs",
        "squashfs",
        "overlay",
        "composefs",
        "nsfs",
        "fuse.portal",
        "efivarfs",
    ];

    let mut result = Vec::new();
    let mut root_device: Option<String> = None;
    let mut ostree_root = false;

    if let Some(root) = rows.iter().find(|row| row.5 == "/") {
        if root.1 == "overlay" || root.1 == "composefs" {
            ostree_root = true;

            let backing_output = run("df", &["-hPT", "/sysroot"]);
            if let Some(line) = backing_output.lines().nth(1) {
                let fields: Vec<&str> = line.split_whitespace().collect();

                if fields.len() >= 7 {
                    let device = fields[0].to_string();
                    let filesystem_type = fields[1];
                    let total = fields[2];
                    let used = fields[3];
                    let percent = fields[5];

                    if !excluded_types.contains(&filesystem_type) {
                        root_device = Some(device.clone());
                        let value = format!(
                            "{device} · {used} / {total} ({percent}) · {filesystem_type} · OSTree backing"
                        );
                        result.push(("/".to_string(), value));
                    }
                }
            }
        }
    }

    for (device, filesystem_type, total, used, percent, mount) in rows {
        if excluded_types.contains(&filesystem_type.as_str()) {
            continue;
        }

        if !mount.starts_with('/') {
            continue;
        }

        if ostree_root && (mount == "/" || mount == "/sysroot") {
            continue;
        }

        if mount == "/etc" && root_device.as_deref() == Some(device.as_str()) {
            continue;
        }

        let value = format!("{device} · {used} / {total} ({percent}) · {filesystem_type}");

        result.push((mount, value));
    }

    result
}

fn battery_health(path: &std::path::Path) -> String {
    let read_number = |field: &str| -> Option<u64> {
        fs::read_to_string(path.join(field))
            .ok()?
            .trim()
            .parse::<u64>()
            .ok()
    };

    let energy = (
        read_number("energy_full"),
        read_number("energy_full_design"),
    );
    let charge = (
        read_number("charge_full"),
        read_number("charge_full_design"),
    );

    let ratio = match energy {
        (Some(full), Some(design)) if design > 0 => Some((full as f64 / design as f64) * 100.0),
        _ => match charge {
            (Some(full), Some(design)) if design > 0 => Some((full as f64 / design as f64) * 100.0),
            _ => None,
        },
    };

    let reported = fs::read_to_string(path.join("health"))
        .unwrap_or_default()
        .trim()
        .to_string();

    match (ratio, reported.is_empty()) {
        (Some(percent), false) => format!("{percent:.1}% of design capacity · {reported}"),
        (Some(percent), true) => format!("{percent:.1}% of design capacity"),
        (None, false) => reported,
        (None, true) => "Not reported".to_string(),
    }
}

fn power_summary() -> String {
    let mut battery = None;
    let mut adapter_online = None;

    if let Ok(entries) = fs::read_dir("/sys/class/power_supply") {
        for entry in entries.flatten() {
            let path = entry.path();
            let kind = read(path.join("type").to_str().unwrap_or(""));

            if kind == "Battery" {
                let name = entry.file_name().to_string_lossy().to_string();
                let capacity = read(path.join("capacity").to_str().unwrap_or(""));
                let status = read(path.join("status").to_str().unwrap_or(""));
                let health = battery_health(&path);

                if !capacity.is_empty() {
                    battery = Some((name, capacity, status, health));
                }
            } else if kind == "Mains" {
                let online = read(path.join("online").to_str().unwrap_or(""));
                adapter_online = Some(online == "1");
            }
        }
    }

    match (battery, adapter_online) {
        (Some((name, capacity, status, health)), Some(true)) => {
            format!("{name}: {capacity}% · {status} · Health {health} · AC connected")
        }
        (Some((name, capacity, status, health)), Some(false)) => {
            format!("{name}: {capacity}% · {status} · Health {health} · On battery")
        }
        (Some((name, capacity, status, health)), None) => {
            format!("{name}: {capacity}% · {status} · Health {health}")
        }
        (None, Some(true)) => "AC connected · No battery detected".to_string(),
        (None, Some(false)) => "No battery detected · AC disconnected".to_string(),
        (None, None) => "Power information unavailable".to_string(),
    }
}

fn host_identity() -> String {
    let vendor = read("/sys/class/dmi/id/sys_vendor");
    let product = read("/sys/class/dmi/id/product_name");

    if product.is_empty() {
        return if vendor.is_empty() {
            "Unknown".to_string()
        } else {
            vendor
        };
    }

    if vendor.is_empty()
        || product
            .to_ascii_lowercase()
            .contains(&vendor.to_ascii_lowercase())
    {
        product
    } else {
        format!("{vendor} {product}")
    }
}

fn system_info() {
    section("SYSTEM");
    item("Host", &host_identity());

    let os = read("/etc/os-release");
    for key in ["PRETTY_NAME", "VERSION_ID"] {
        if let Some(value) = os.lines().find(|l| l.starts_with(&format!("{key}="))) {
            item(
                if key == "PRETTY_NAME" {
                    "Operating system"
                } else {
                    "Version"
                },
                value
                    .split_once('=')
                    .map(|(_, v)| v.trim_matches('"'))
                    .unwrap_or(""),
            );
        }
    }

    item("Hostname", &read("/etc/hostname"));
    item("Kernel", &run("uname", &["-r"]));
    item("Architecture", &run("uname", &["-m"]));
    item("Uptime", &uptime_text());

    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let session = std::env::var("XDG_SESSION_TYPE").unwrap_or_default();

    item("Desktop", &desktop);
    let desktop_ver = desktop_version();
    if !desktop_ver.is_empty() {
        item("Desktop version", &desktop_ver);
    }
    item("Session", &session);
    item("Shell", &shell_summary());
    item("Locale", &locale_summary());
    item("Terminal", &terminal_summary());

    let terminal_font = terminal_font_summary();
    if !terminal_font.is_empty() {
        item("Terminal font", &terminal_font);
    }

    item("Packages", &package_summary());

    let manager = run("systemctl", &["is-system-running"]);
    item("System state", &manager);

    let packages = run("rpm", &["-qa"]);
    if !packages.is_empty() {
        item("RPM packages", &packages.lines().count().to_string());
    }

    let processes = fs::read_dir("/proc")
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().parse::<u32>().is_ok())
        .count();
    item("Processes", &processes.to_string());

    let boot = read("/sys/class/dmi/id/bios_vendor");
    let bios_version = read("/sys/class/dmi/id/bios_version");
    item("BIOS", &format!("{boot} {bios_version}").trim().to_string());

    let chassis = read("/sys/class/dmi/id/chassis_type");
    item("Chassis type", &chassis);
}

fn power_info() {
    section("POWER");

    let mut found = false;
    if let Ok(entries) = fs::read_dir("/sys/class/power_supply") {
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            let kind = read(path.join("type").to_str().unwrap_or(""));

            if kind == "Battery" {
                item("Battery", &name);
                item("Status", &read(path.join("status").to_str().unwrap_or("")));
                item(
                    "Capacity",
                    &format!("{}%", read(path.join("capacity").to_str().unwrap_or(""))),
                );
                item("Health", &battery_health(&path));
                found = true;
            } else if kind == "Mains" {
                let online = read(path.join("online").to_str().unwrap_or(""));
                item(
                    "Power adapter",
                    if online == "1" {
                        "AC connected"
                    } else {
                        "AC disconnected"
                    },
                );
                found = true;
            }
        }
    }

    if !found {
        item("Power", "No battery or adapter information available");
    }
}

fn thunderbolt_info() {
    section("THUNDERBOLT / USB4");

    let root = std::path::Path::new("/sys/bus/thunderbolt/devices");
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(_) => {
            item("Controller", "Thunderbolt sysfs interface unavailable");
            return;
        }
    };

    let mut controllers = 0usize;
    let mut host_routers = 0usize;
    let mut external_devices = 0usize;

    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();

        let attr = |field: &str| -> String {
            fs::read_to_string(path.join(field))
                .unwrap_or_default()
                .trim()
                .to_string()
        };

        if name.starts_with("domain") {
            controllers += 1;
            item("Controller", &name);

            let security = attr("security");
            if !security.is_empty() {
                item("Security mode", &security);
            }

            if let Ok(canonical) = fs::canonicalize(&path) {
                if let Some(pci_path) = canonical.parent() {
                    if let Some(bdf) = pci_path.file_name() {
                        let bdf = bdf.to_string_lossy().to_string();
                        let description = run("lspci", &["-s", &bdf]);
                        if !description.is_empty() {
                            item("Controller PCI", &description);
                        }
                    }
                }
            }
            continue;
        }

        let device_name = attr("device_name");
        let vendor_name = attr("vendor_name");
        let generation = attr("generation");
        let authorized = attr("authorized");
        let rx_speed = attr("rx_speed");
        let tx_speed = attr("tx_speed");

        // 0-0 is the host router, not an attached external peripheral.
        if name == "0-0" {
            host_routers += 1;
            let identity = match (vendor_name.is_empty(), device_name.is_empty()) {
                (false, false) => format!("{vendor_name} {device_name}"),
                (false, true) => vendor_name,
                (true, false) => device_name,
                (true, true) => name.clone(),
            };
            item("Host router", &identity);

            if !generation.is_empty() {
                item("Generation", &generation);
            }
            if !authorized.is_empty() {
                item(
                    "Host authorization",
                    if authorized == "1" {
                        "Authorized"
                    } else {
                        "Not authorized"
                    },
                );
            }
            continue;
        }

        external_devices += 1;
        let identity = match (vendor_name.is_empty(), device_name.is_empty()) {
            (false, false) => format!("{vendor_name} {device_name}"),
            (false, true) => vendor_name,
            (true, false) => device_name,
            (true, true) => name.clone(),
        };
        item("Connected device", &identity);

        if !generation.is_empty() {
            item("Generation", &generation);
        }
        if !authorized.is_empty() {
            item(
                "Authorization",
                if authorized == "1" {
                    "Authorized"
                } else {
                    "Not authorized"
                },
            );
        }
        if !rx_speed.is_empty() {
            item("Receive link", &rx_speed);
        }
        if !tx_speed.is_empty() {
            item("Transmit link", &tx_speed);
        }

        let security = attr("security");
        if !security.is_empty() {
            item("Device security", &security);
        }
    }

    if controllers == 0 {
        item(
            "Controller",
            "No controller exposed through Thunderbolt sysfs",
        );
    }
    if host_routers == 0 && controllers > 0 {
        item("Host router", "No router details exposed");
    }
    if external_devices == 0 {
        item("External devices", "None detected");
    }
}

pub fn print_info() {
    print_info_layout(None);
}

pub fn print_info_with_logo(logo: Vec<String>) {
    print_info_layout(Some((logo, 60)));
}

fn print_info_layout(logo: Option<(Vec<String>, usize)>) {
    PANELS.with(|p| p.borrow_mut().clear());
    system_info();
    cpu_info();
    memory_info();
    graphics_info();
    display_info();
    storage_info();
    network_info(false);
    peripheral_info();
    thunderbolt_info();
    power_info();
    render_panels(logo);
}

// Compact system overview for Sorabbyngo Fastfetch.
pub fn print_fast_info() {
    print_fast_info_layout(None);
}

pub fn print_fast_info_with_logo(logo: Vec<String>) {
    print_fast_info_layout(Some((logo, 52)));
}

fn print_fast_info_layout(logo: Option<(Vec<String>, usize)>) {
    PANELS.with(|p| p.borrow_mut().clear());
    section("SYSTEM");
    item("Host", &host_identity());

    let os = read("/etc/os-release");
    if let Some(line) = os.lines().find(|l| l.starts_with("PRETTY_NAME=")) {
        item(
            "OS",
            line.split_once('=')
                .map(|(_, v)| v.trim_matches('"'))
                .unwrap_or(""),
        );
    }

    item("Hostname", &read("/etc/hostname"));
    item("Kernel", &run("uname", &["-r"]));

    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let session = std::env::var("XDG_SESSION_TYPE").unwrap_or_default();
    item("Desktop", &desktop);
    item("Session", &session);

    item("Uptime", &uptime_text());
    item("Packages", &package_summary());
    item("Shell", &shell_summary());
    item("Locale", &locale_summary());
    item("Terminal", &terminal_summary());

    let terminal_font = terminal_font_summary();
    if !terminal_font.is_empty() {
        item("Terminal font", &terminal_font);
    }

    let desktop_ver = desktop_version();
    if !desktop_ver.is_empty() {
        item("Desktop version", &desktop_ver);
    }

    section("HARDWARE");

    let cpu = read("/proc/cpuinfo");
    let model = cpu
        .lines()
        .find(|l| l.starts_with("model name"))
        .and_then(|l| l.split_once(':'))
        .map(|(_, v)| v.trim())
        .unwrap_or("Unknown");

    let threads = cpu.lines().filter(|l| l.starts_with("processor")).count();

    item("CPU", model);
    item("Threads", &threads.to_string());

    let mem = read("/proc/meminfo");
    let get_kb = |key: &str| -> u64 {
        mem.lines()
            .find(|l| l.starts_with(key))
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|v| v.parse().ok())
            .unwrap_or(0)
    };

    let total = get_kb("MemTotal:");
    let available = get_kb("MemAvailable:");
    let used = total.saturating_sub(available);
    let ram_percent = if total > 0 { used * 100 / total } else { 0 };

    item(
        "Memory",
        &format!(
            "{:.1} / {:.1} GiB ({ram_percent}%)",
            used as f64 / 1_048_576.0,
            total as f64 / 1_048_576.0
        ),
    );

    let swap_total = get_kb("SwapTotal:");
    let swap_free = get_kb("SwapFree:");
    if swap_total > 0 {
        let swap_used = swap_total.saturating_sub(swap_free);
        let swap_percent = swap_used * 100 / swap_total;
        item(
            "Swap",
            &format!(
                "{:.1} / {:.1} GiB ({swap_percent}%)",
                swap_used as f64 / 1_048_576.0,
                swap_total as f64 / 1_048_576.0
            ),
        );
    }

    for (mount, usage) in filesystem_usage() {
        if mount == "/" || mount == "/home" {
            item("Disk", &format!("{mount} · {usage}"));
        }
    }

    item("Battery", &power_summary());

    if let Ok(entries) = fs::read_dir("/sys/class/drm") {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.starts_with("card") || name.contains('-') {
                continue;
            }

            let device = entry.path().join("device");
            if !device.exists() {
                continue;
            }

            let bdf = fs::canonicalize(&device)
                .ok()
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
                .unwrap_or_default();

            let gpu = if !bdf.is_empty() {
                run("lspci", &["-s", &bdf])
            } else {
                String::new()
            };

            let driver = fs::read_link(device.join("driver"))
                .ok()
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
                .unwrap_or_default();

            item("GPU", &format!("{} ({})", gpu, driver));
        }
    }

    if let Ok(entries) = fs::read_dir("/sys/class/drm") {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.starts_with("card") || !name.contains('-') {
                continue;
            }

            let path = entry.path();
            if read(path.join("status").to_str().unwrap_or("")) == "connected" {
                let mode = read(path.join("modes").to_str().unwrap_or(""));
                item(
                    "Display",
                    &format!("{} {}", name, mode.lines().next().unwrap_or("")),
                );
            }
        }
    }

    physical_storage_info(true);

    network_info(true);
    render_panels(logo);
}
