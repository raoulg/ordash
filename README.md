# ordash 📊

A beautiful, real-time terminal dashboard for monitoring your [OpenRouter](https://openrouter.ai/) API usage and spending rates. Built with Rust 🦀 and Ratatui.

![Dashboard Preview](https://placeholder.com/dashboard_screenshot.png)

## Features

*   **Real-time Monitoring:** Updates every few seconds to show live activity.
*   **Dual-Line Graph:**
    *   **Live Rate:** Instant spending speed (Yellow `*`).
    *   **Avg Rate:** Session trend line (Cyan `⠤`).
*   **Visual Limits:** Gauge showing how close you are to your credit limit.
*   **Visual Aesthetics:** Sci-fi inspired TUI with auto-scaling graphs.
*   **Secure:** API key is masked in the UI.

## Installation

### Option 1: From Source (Rust Developers)
If you have Rust installed (`cargo`), you can install it directly from git:

```bash
cargo install --git https://github.com/YOUR_USERNAME/ordash
```

Or clone and build locally:

```bash
git clone https://github.com/YOUR_USERNAME/ordash.git
cd ordash
cargo install --path .
```

### Option 2: Homebrew (macOS/Linux)
*(Coming Soon - You need to set up the tap first)*

## Usage

1.  **Get your API Key** from [OpenRouter Keys](https://openrouter.ai/keys).
2.  **Set the Environment Variable:**

    ```bash
    export OPENROUTER_API_KEY="sk-or-v1-..."
    ```
3.  **Run the Dashboard:**

    ```bash
    ordash
    ```

## License

MIT