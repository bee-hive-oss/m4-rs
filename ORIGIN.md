# Origin of `tests/gnu_m4_testsuite`

The files in `tests/gnu_m4_testsuite/` are the official GNU M4 1.4.21 checks/ documentary suite
from GNU M4 1.4.21, copied from the official tarball and not
modified.

- Upstream package: GNU M4
- Version: 1.4.21
- Released: 6 February 2026
- Official download directory: <https://ftp.gnu.org/gnu/m4/>
- Tarball: <https://ftp.gnu.org/gnu/m4/m4-1.4.21.tar.xz>
- SHA-256: `f25c6ab51548a73a75558742fb031e0625d6485fe5f9155949d6486a2408ab66`
- License of the imported tests: GNU GPL version 3, same as the upstream
  package (see the upstream COPYING in the tarball).

The SHA-256 was computed from the official tarball downloaded from
ftp.gnu.org. `tests/run_gnu_testsuite.sh` runs this suite against this
project's `m4` binary. It does not modify the imported files.

242 numbered check files plus stackovf.test, driven by checks/check-them. The upstream tests/ tree is gnulib unit tests and is not imported.
