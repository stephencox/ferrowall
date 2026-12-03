// firmware.volt's trim of a package version to its changelog release: the patch, revision
// and architecture suffixes cut off, and (26.7.10) a ".0" release named without it.
export function releaseOf(version: string): string {
  return version.replace(/[p_-].*/, "").replace(/\.0/, "");
}
