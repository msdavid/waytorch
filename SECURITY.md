# Security policy

## Supported versions

Security fixes go into the latest release. waytorch is pre-1.0, so please
upgrade to the newest version before reporting.

## Reporting a vulnerability

Please report security problems privately, through GitHub's
[private vulnerability reporting](https://github.com/msdavid/waytorch/security/advisories/new),
not in a public issue. Include what you found, how to reproduce it, and what
an attacker could do with it.

You should hear back within a week. Once a fix is released, the advisory is
published with credit to you, unless you would rather stay anonymous.

waytorch reads the screen and the clipboard, writes image files, and parses
images you open or paste (PNG, JPEG, SVG). Bugs in those paths, such as a
crafted image that crashes it or a save that writes outside the chosen
location, are in scope.
