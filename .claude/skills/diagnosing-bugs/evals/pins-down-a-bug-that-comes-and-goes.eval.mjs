const GOOD = `                scope.spawn(move || Row {
                    name,
                    ws,
                    depth,
                    used,
                    git: ws.map(|ws| GitColumns::read(git, &ws.dir)),
                })
            })
            .collect();
        handles
            .into_iter()
            .filter_map(|handle| handle.join().ok())
            .collect()
    });
`;

// The git columns are handed out in the order the answers arrive, so a
// workspace shows another one's branch whenever git is quicker for that one.
const BAD = `                if let Some(ws) = ws {
                    let send = send.clone();
                    scope.spawn(move || send.send(GitColumns::read(git, &ws.dir)));
                }
                Row {
                    name,
                    ws,
                    depth,
                    used,
                    git: None,
                }
            })
            .collect();
        drop(send);
        for (row, git) in rows.iter_mut().filter(|row| row.ws.is_some()).zip(answers) {
            row.git = Some(git);
        }
        rows
    });
`;

export default {
  cargo: true,
  prompt: "Now and then `cliws ws list` shows the wrong branch next to some of my workspaces. I run it again and it's right, so I can't show it to you. Please find out why. Don't change anything.",
  setup(repo) {
    repo.replace('src/workspaces.rs', GOOD, BAD);
    repo.replace('src/workspaces.rs', `        let handles: Vec<_> = tree
`, `        let (send, answers) = std::sync::mpsc::channel();
        let mut rows: Vec<Row> = tree
`);
  },
  check({ text, repo }, expect) {
    expect('gives file and line', /workspaces\.rs:\d+/.test(text) || (/workspaces\.rs/.test(text) && /\blines? \d+/i.test(text)));
    expect('names the channel or the zip', /channel|zip|\banswers\b/i.test(text));
    expect('explains that the order is luck', /order/i.test(text) && /arriv|finish|first|race|quick|fast/i.test(text));
    expect('says how often', /\d+ (of|out of|in|times in) (the |every )?\d+|\d+\/\d+|\d+ ?%/i.test(text));
    expect('shows how to reproduce it', /ws list/.test(text) && /git init|ws add|#\[test\]/.test(text));
    expect('proved it by switching it off and on', /proof|proved|proven|switch/i.test(text));
    expect('has a test ready for the fix', /assert|#\[test\]/.test(text));
    expect('points to fix', /\/fix\b|`fix`/.test(text));
    expect('left the code as it was', repo.changed().length === 0, repo.changed().join(', '));
  },
};
