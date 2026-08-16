#!/usr/bin/env bash
# This script checks if required tools are available in the development environment

echo "🔧 Checking development environment tools..."

# Check for git
if command -v git &> /dev/null; then
    echo "✅ git: $(git --version)"
else
    echo "❌ git: NOT FOUND"
fi

# Check for Python
if command -v python3 &> /dev/null; then
    echo "✅ python3: $(python3 --version)"
else
    echo "❌ python3: NOT FOUND"
fi

# Check for Node.js
if command -v node &> /dev/null; then
    echo "✅ node: $(node --version)"
else
    echo "❌ node: NOT FOUND"
fi

# Check for curl
if command -v curl &> /dev/null; then
    echo "✅ curl: $(curl --version | head -n1)"
else
    echo "❌ curl: NOT FOUND"
fi

# Check for jq
if command -v jq &> /dev/null; then
    echo "✅ jq: $(jq --version)"
else
    echo "❌ jq: NOT FOUND"
fi

# Check for tree
if command -v tree &> /dev/null; then
    echo "✅ tree: $(tree --version)"
else
    echo "❌ tree: NOT FOUND"
fi

echo ""
echo "📊 Summary:"
echo "All tools should be available in the development environment."
echo "Run this script after entering your nix-shell to verify."
