# The window is a quiet frame around the work, and color only says something

2026-12-26

The terminals are what people look at all day, and what runs in them brings its own colors. So the title bar, sidebar, tab bar and status bar are one neutral frame, and the terminal, the start screen and the panel are cards on it. Color is kept for four things: a workspace's icon, what is chosen (teal), a session that waits (amber), and how something went. Names of workspaces were in their color before, which looked cheerful, and made the one amber dot that matters hard to find.

- **Dark stays the default**, also where Windows is light. The window was dark for everyone who has it, and most CLIs pick their colors for a dark terminal. Light, or following Windows, is a choice in Settings.
- **In the light theme xterm.js may change a program's colors** (`minimumContrastRatio`): pale yellow on white can't be read. In the dark one they stay as the program chose them.
- **The light theme on a see-through window draws terminals with xterm.js's DOM renderer.** Its WebGL one blends dark text on a transparent canvas so thin that dim text disappears. The DOM one is slower, which only shows with a lot of output. Try again when xterm.js is upgraded.
- **The theme is kept by the window** (localStorage), not in `config.toml`: like its text size and its sidebar's width, it belongs to this screen.
