use anyhow::{Context, Result};
use crossterm::{
    event::{self, Event, KeyCode, KeyEventKind},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{
    prelude::*,
    symbols,
    widgets::{
        Axis, Block, Borders, Cell, Chart, Dataset, Gauge, GraphType, Paragraph, Row, Table,
    },
};
use reqwest::Client;
use serde::Deserialize;
use std::{
    env,
    io,
    time::{Duration, Instant},
};
use tokio::sync::mpsc;

// --- Data Structures ---

#[derive(Debug, Deserialize, Clone, Default)]
struct KeyData {
    label: String,
    usage: f64,
    limit: Option<f64>,
    limit_remaining: Option<f64>,
}

#[derive(Debug, Deserialize)]
struct ApiResponse {
    data: KeyData,
}

struct App {
    data: KeyData,
    api_key_masked: String,
    chart_data: Vec<(f64, f64)>, // (Elapsed Time, Live Rate)
    avg_data: Vec<(f64, f64)>,   // (Elapsed Time, Avg Rate)
    window: [f64; 2],            // X-Axis Window [start, end]
    start_time: Instant,
    start_usage: f64,
    last_usage: f64,
    last_check: Instant,
    last_update_success: Instant,
    next_poll_in: Duration,
    refresh_rate: Duration,
}

impl App {
    fn new(api_key: &str) -> Self {
        let masked = if api_key.len() > 8 {
            format!("{}...{}", &api_key[..4], &api_key[api_key.len() - 4..])
        } else {
            "****".to_string()
        };

        Self {
            data: KeyData::default(),
            api_key_masked: masked,
            chart_data: Vec::with_capacity(100),
            avg_data: Vec::with_capacity(100),
            window: [0.0, 60.0],
            start_time: Instant::now(),
            start_usage: 0.0,
            last_usage: 0.0,
            last_check: Instant::now(),
            last_update_success: Instant::now(),
            next_poll_in: Duration::from_secs(0),
            refresh_rate: Duration::from_secs(2),
        }
    }

    fn update_data(&mut self, new_data: KeyData) {
        let now = Instant::now();
        
        if self.start_usage == 0.0 && new_data.usage > 0.0 {
            self.start_usage = new_data.usage;
            self.last_usage = new_data.usage;
        }

        let elapsed_total = now.duration_since(self.start_time).as_secs_f64();
        let elapsed_since_last = now.duration_since(self.last_check).as_secs_f64();

        // Live Rate
        let rate_per_hour = if elapsed_since_last > 0.0 && self.last_usage > 0.0 {
            let usage_diff = new_data.usage - self.last_usage;
            if usage_diff >= 0.0 {
                 (usage_diff / elapsed_since_last) * 3600.0
            } else {
                0.0 
            }
        } else {
            0.0
        };

        // Avg Rate
        let session_spend = new_data.usage - self.start_usage;
        let avg_rate = if elapsed_total > 1.0 {
             (session_spend / elapsed_total) * 3600.0
        } else {
            0.0
        };

        // Update Chart Data
        self.chart_data.push((elapsed_total, rate_per_hour));
        self.avg_data.push((elapsed_total, avg_rate));
        
        // Keep window moving (show last 60 seconds of activity)
        if elapsed_total > 60.0 {
            self.window = [elapsed_total - 60.0, elapsed_total];
        } else {
             self.window = [0.0, 60.0];
        }

        // Prune old data
        if self.chart_data.len() > 200 {
            self.chart_data.remove(0);
            self.avg_data.remove(0);
        }

        self.last_usage = new_data.usage;
        self.last_check = now;
        self.last_update_success = now;
        self.data = new_data;
    }
}

// --- API Handling ---

async fn fetch_usage(api_key: String) -> Result<KeyData> {
    let client = Client::new();
    let resp = client
        .get("https://openrouter.ai/api/v1/auth/key")
        .header("Authorization", format!("Bearer {}", api_key))
        .send()
        .await?
        .json::<ApiResponse>()
        .await?;
    Ok(resp.data)
}

// --- Main ---

#[tokio::main]
async fn main() -> Result<()> {
    let api_key = env::var("OPENROUTER_API_KEY").context("OPENROUTER_API_KEY must be set")?;

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let mut app = App::new(&api_key);
    let (tx, mut rx) = mpsc::channel(10);
    let api_key_clone = api_key.clone();

    if let Ok(data) = fetch_usage(api_key_clone.clone()).await {
        app.update_data(data);
    }

    tokio::spawn(async move {
        for _ in 0..5 {
            tokio::time::sleep(Duration::from_secs(3)).await;
             if let Ok(data) = fetch_usage(api_key_clone.clone()).await {
                let _ = tx.send((data, Duration::from_secs(3))).await;
            }
        }
        loop {
             tokio::time::sleep(Duration::from_secs(15)).await;
             if let Ok(data) = fetch_usage(api_key_clone.clone()).await {
                let _ = tx.send((data, Duration::from_secs(15))).await;
            }
        }
    });

    let tick_rate = Duration::from_millis(250);
    let mut last_tick = Instant::now();

    loop {
        let elapsed_since_update = app.last_update_success.elapsed();
        app.next_poll_in = app.refresh_rate.checked_sub(elapsed_since_update).unwrap_or(Duration::ZERO);

        terminal.draw(|f| ui(f, &app))?;

        let timeout = tick_rate
            .checked_sub(last_tick.elapsed())
            .unwrap_or_else(|| Duration::from_secs(0));

        if crossterm::event::poll(timeout)? {
            if let Event::Key(key) = event::read()? {
                if key.kind == KeyEventKind::Press {
                    match key.code {
                        KeyCode::Char('q') | KeyCode::Esc => break,
                        _ => {}
                    }
                }
            }
        }

        if last_tick.elapsed() >= tick_rate {
            while let Ok((new_data, rate)) = rx.try_recv() {
                app.refresh_rate = rate;
                app.update_data(new_data);
            }
            last_tick = Instant::now();
        }
    }

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;

    Ok(())
}

fn ui(f: &mut Frame, app: &App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Length(8),
            Constraint::Length(8),
            Constraint::Min(5),
            Constraint::Length(1),
        ])
        .split(f.area());

    // --- Header ---
    let header_text = format!(" OpenRouter Dashboard | Label: {} | Key: {} ", app.data.label, app.api_key_masked);
    let title = Paragraph::new(header_text)
        .block(Block::default().borders(Borders::ALL).border_style(Style::default().fg(Color::Cyan)))
        .style(Style::default().bold().fg(Color::White));
    f.render_widget(title, chunks[0]);

    // --- Row 1: Account Stats ---
    let row1_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(chunks[1]);

    let limit = app.data.limit.unwrap_or(0.0);
    let remaining = app.data.limit_remaining.unwrap_or(0.0);
    let spent = app.data.usage;
    let status_str = if remaining > 0.0 { "Active" } else { "Depleted" };

    let limit_str = format!("${:.4}", limit);
    let remaining_str = format!("${:.4}", remaining);
    let spent_str = format!("${:.4}", spent);

    let rows_account = vec![
        Row::new(vec![Cell::from("Status"), Cell::from(status_str).style(if remaining > 0.0 { Style::default().fg(Color::Green) } else { Style::default().fg(Color::Red) })]),
        Row::new(vec!["Total Limit", &limit_str]),
        Row::new(vec!["Remaining", &remaining_str]),
        Row::new(vec!["Total Spent", &spent_str]),
    ];
    let table_account = Table::new(rows_account, [Constraint::Percentage(40), Constraint::Percentage(60)])
        .block(Block::default().title(" Account Details ").borders(Borders::ALL).border_style(Style::default().fg(Color::Blue)));
    f.render_widget(table_account, row1_chunks[0]);

    let gauge_block = Block::default().title(" Limit Usage ").borders(Borders::ALL).border_style(Style::default().fg(Color::Magenta));
    let ratio = if limit > 0.0 { spent / limit } else { 0.0 };
    let gauge = Gauge::default()
        .block(gauge_block)
        .gauge_style(Style::default().fg(Color::Magenta).bg(Color::Black))
        .percent((ratio * 100.0).min(100.0) as u16)
        .label(format!("{:.1}% Used", ratio * 100.0));
    f.render_widget(gauge, row1_chunks[1]);

    // --- Row 2: Session Stats ---
    let elapsed = app.start_time.elapsed();
    let session_spend = spent - app.start_usage;
    let avg_rate_hr = if elapsed.as_secs_f64() > 5.0 {
        (session_spend / elapsed.as_secs_f64()) * 3600.0
    } else {
        0.0
    };
    
    let live_rate_hr = app.chart_data.last().map(|v| v.1).unwrap_or(0.0);

    let elapsed_str = format!("{:02}:{:02}:{:02}", elapsed.as_secs() / 3600, (elapsed.as_secs() % 3600) / 60, elapsed.as_secs() % 60);
    let session_spend_str = format!("${:.6}", session_spend);
    let live_rate_str = format!("${:.4}/hr", live_rate_hr);
    let avg_rate_str = format!("${:.4}/hr", avg_rate_hr);

    let rows_session = vec![
        Row::new(vec!["Elapsed", &elapsed_str]),
        Row::new(vec!["Session Spend", &session_spend_str]),
        Row::new(vec!["Live Rate", &live_rate_str]),
        Row::new(vec!["Avg Rate", &avg_rate_str]),
    ];
    let table_session = Table::new(rows_session, [Constraint::Percentage(40), Constraint::Percentage(60)])
        .block(Block::default().title(" Session Stats ").borders(Borders::ALL).border_style(Style::default().fg(Color::Green)));
    f.render_widget(table_session, chunks[2]);

    // --- Bottom: Chart ---
    let chart_title = Line::from(vec![
        Span::styled(" Spending Rate ", Style::default().fg(Color::White)),
        Span::styled(" * Live ", Style::default().fg(Color::Yellow)),
        Span::styled(" ⠤ Avg ", Style::default().fg(Color::Cyan)),
    ]);

    let chart_block = Block::default()
        .title(chart_title)
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::White));

    // Calculate Y-Axis bounds
    let max_live = app.chart_data.iter().map(|(_, r)| *r).fold(0.0, f64::max);
    let max_avg = app.avg_data.iter().map(|(_, r)| *r).fold(0.0, f64::max);
    let max_rate = max_live.max(max_avg);
    let y_max = if max_rate > 0.01 { max_rate * 1.2 } else { 0.01 }; // Minimum scale

    let datasets = vec![
        Dataset::default()
            .name("Live")
            .marker(symbols::Marker::Dot)
            .style(Style::default().fg(Color::Yellow))
            .graph_type(GraphType::Line)
            .data(&app.chart_data),
        Dataset::default()
            .name("Avg")
            .marker(symbols::Marker::Braille)
            .style(Style::default().fg(Color::Cyan))
            .graph_type(GraphType::Line)
            .data(&app.avg_data),
    ];

    // Dynamic Labels
    let y_labels = vec![
        Span::styled("0.00", Style::default().fg(Color::Gray)),
        Span::styled(format!("{:.3}", y_max/2.0), Style::default().fg(Color::Gray)),
        Span::styled(format!("{:.3}", y_max), Style::default().bold()),
    ];

    let x_labels = vec![
        Span::styled(format!("{:.0}s", app.window[0]), Style::default().fg(Color::Gray)),
        Span::styled(format!("{:.0}s", app.window[1]), Style::default().fg(Color::Gray)),
    ];

    let chart = Chart::new(datasets)
        .block(chart_block)
        .x_axis(
            Axis::default()
                .title("Time (s)")
                .style(Style::default().fg(Color::Gray))
                .bounds(app.window)
                .labels(x_labels),
        )
        .y_axis(
            Axis::default()
                .title("Rate ($/hr)")
                .style(Style::default().fg(Color::Gray))
                .bounds([0.0, y_max])
                .labels(y_labels),
        );

    f.render_widget(chart, chunks[3]);

    // --- Footer ---
    let refresh_text = format!(" Refreshing in {:2}s... | Press 'q' to quit ", app.next_poll_in.as_secs());
    let footer = Paragraph::new(refresh_text).style(Style::default().fg(Color::DarkGray));
    f.render_widget(footer, chunks[4]);
}
