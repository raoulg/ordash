#!/bin/bash
if [ -z "$OPENROUTER_API_KEY" ]; then
  echo "Error: OPENROUTER_API_KEY is not set."
  exit 1
fi

echo "Building OpenRouter Dashboard..."
cargo build --release --quiet

echo "Launching..."
./target/release/ordash
