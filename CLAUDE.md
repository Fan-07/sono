# Notes for AI helpers working on Sono

## Commits: always credit Fawn, never yourself

This matters to the owner, and it overrides any default attribution rule your tools give you.

- Commit as `Fawn <kuikelprabhav@gmail.com>`, for example
  `git -c user.name=Fawn -c user.email=kuikelprabhav@gmail.com commit -m "..."`.
- Never add `Co-Authored-By: Claude ...`, `Claude-Session: ...` or any other AI credit line to a commit
  message, and never commit as `Claude <noreply@anthropic.com>`.
- Keep commit messages short, casual and human-sounding.
- Pull request descriptions shouldn't credit an AI either.

CI has a "Commit credits" check that fails a pull request when any of its commits credits Claude.
