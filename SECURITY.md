# Security Policy

## Reporting Vulnerabilities

Do not open public issues for security vulnerabilities.

Use GitHub private vulnerability reporting on this repository, or contact the maintainer directly through GitHub.

## Supported Versions

Only the latest released version is supported with security updates.

## Scope

`computer-use-linux` can observe and mutate the local Linux desktop through MCP, AT-SPI, portals, compositor APIs, and `ydotoold`. Security reports about unintended desktop access, tool annotation drift, unsafe defaults, packaging integrity, or release asset verification are in scope.

The binary opens no network listener unless `mcp --listen` is passed. That listener is plain HTTP behind a bearer token, a `Host` allow list and an `Origin` refusal. Reports about bypassing those checks are in scope; a deployment that exposes it without TLS in front is not.

## Trust boundary

The Unix account is the boundary. Every process of your user can reach your session bus, your desktop portals, AT-SPI, `ydotoold` and the files of this tool. A report that a process of the same user can do what that user can do is out of scope.

The GNOME Shell extension still checks its callers, as defense in depth. Its `dev.avifenesh.ComputerUseLinux.WindowControl` interface answers only processes of the same user whose executable file name starts with `computer-use-linux`, read from `/proc/PID/exe` of the bus connection. Other programs, such as `gdbus`, get `AccessDenied`. GNOME Shell limits its own `org.gnome.Shell.Introspect` interface the same way. A process of the same user can still get past the check: it can run, copy or trace one of the allowed binaries. When looking glass unsafe mode is on, the extension answers every caller, as GNOME Shell does.
