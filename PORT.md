# What the port installs beside ferrowall

ferrowall runs only programs OPNsense itself ships: configd actions, `pluginctl`, the `rc.*`
scripts and `run_migrations.php`. Where a save in the stock GUI calls a PHP function that has
none of these as an entry point, and the function is too much to port, the port installs one
small helper that calls OPNsense's own function and nothing else. Every such case is listed
here, with what would let it go.

## `ferrowall-configure.php`

Installed as `/usr/local/ferrowall/libexec/ferrowall-configure.php`, with the configd action
`ferrowall configure <step>` (`port/files/actions_ferrowall.conf`). ferrowall reaches it only
through configd. It takes one step name and refuses any other.

| Step | Calls (`system.inc`) | Needed by |
|------|----------------------|-----------|
| `timezone` | `system_timezone_configure()` | System: Settings: General |
| `hostname` | `system_hostname_configure()` | System: Settings: General |
| `login` | `system_login_configure()` | System: Settings: Administration |
| `kernel` | `system_kernel_configure()` | System: Settings: Miscellaneous |
| `powerd` | `system_powerd_configure()` | System: Settings: Miscellaneous |

The only stock entry point that runs these is `rc.reload_all`, which also reconfigures every
interface, routing and the filter: far more than changing the time zone should.

`port/test/configure.sh` checks the helper on the throwaway VM: valid PHP, an unknown step
refused, and a real step run through configd.

### What would retire it

configd actions in core for the five functions. A request to the OPNsense maintainers could
read:

> The legacy settings pages (`system_general.php`, `system_advanced_admin.php`,
> `system_advanced_misc.php`) apply their changes by calling `system_timezone_configure()`,
> `system_hostname_configure()`, `system_login_configure()`, `system_kernel_configure()` and
> `system_powerd_configure()` in-process. Would you accept configd actions for these
> (`system timezone`, `system hostname`, `system login`, `system kernel`, `system powerd`,
> or under existing names you prefer), so that other front ends and scripts can apply the
> same settings without `rc.reload_all`?

Whether and when to file it is Stephen's call.

## What ferrowall reads directly

System: Settings: Miscellaneous offers the crypto and thermal modules this system has,
which the stock page finds with `file_exists("/boot/kernel/<name>.ko")`. ferrowall checks
the same files itself: reading a file runs no program, so it needs no configd action or
helper step.
