// The browser context's options: the caller's, plus `ignoreHTTPSErrors` when the
// environment opts in with PARITY_INSECURE=1, for a real box whose GUIs serve a
// self-signed certificate. Off by default: the test VMs' tunnels are plain HTTP.
export function contextOptions(env = process.env, options = {}) {
  return env.PARITY_INSECURE === "1"
    ? { ...options, ignoreHTTPSErrors: true }
    : { ...options };
}
