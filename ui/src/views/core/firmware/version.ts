// firmware.volt's trim of the installed version to its changelog release: the patch and
// revision suffixes cut off (26.7.11: `-` no longer cuts), and (26.7.10) a ".0" release
// named without it.
export function releaseOf(version: string): string {
  return version.replace(/[p_].*/, "").replace(/\.0/, "");
}
