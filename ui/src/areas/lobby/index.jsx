// index.php (also "/"): while config.xml carries <trigger_initial_wizard/> the stock
// GUI shows "Starting initial configuration!" and moves to the setup wizard after
// 5 seconds; ?wizard_done shows "Finished initial configuration!" with links to the
// dashboard and the update check; otherwise it redirects to the dashboard.
import { useEffect, useState } from "react";
import { getJson } from "../../lib/api.js";
import { go } from "../../lib/router.js";

function IndexPage({ done }) {
  const [state, setState] = useState(null);
  useEffect(() => {
    getJson("/api/core/initial_setup/status")
      .then((data) => setState(Boolean(data?.trigger_initial_wizard)))
      .catch(() => setState(false));
  }, []);
  const trigger = state === true;
  useEffect(() => {
    if (state === null) return undefined;
    if (!trigger && !done) {
      go("/ui/core/dashboard");
      return undefined;
    }
    if (!trigger) return undefined;
    // <meta http-equiv="refresh" content="5;url=/ui/core/initial_setup">
    const timer = setTimeout(() => go("/ui/core/initial_setup"), 5000);
    return () => clearTimeout(timer);
  }, [state, trigger, done]);
  if (state === null || (!trigger && !done)) return null;
  return (
    <section className="panel lobby-index">
      <header className="panel-head">
        <h2>{trigger ? "Starting initial configuration!" : "Finished initial configuration!"}</h2>
      </header>
      <div className="lobby-index-body">
        {trigger ? (
          <>
            <p>Welcome to OPNsense!</p>
            <p>One moment while we start the initial setup wizard.</p>
            <p>To bypass the wizard, click on the logo in the upper left corner.</p>
          </>
        ) : (
          <>
            <p>Congratulations! OPNsense is now configured.</p>
            <p>
              Please consider donating to the project to help us with our overhead costs. See{" "}
              <a target="_new" href="https://opnsense.org/">our website</a> to donate or purchase available OPNsense support services.
            </p>
            <p>
              Click to <a href="#/">continue to the dashboard</a>. Or click to <a href="#/ui/core/firmware!checkupdate">check for updates</a>.
            </p>
          </>
        )}
      </div>
    </section>
  );
}

const indexPage = (done) => ({ feature: null, parts: [{ type: "lobbyIndex", done }], trail: ["OPNsense"] });

export const pages = {
  "/": indexPage(false),
  "/index.php": indexPage(false),
  "/index.php?wizard_done": indexPage(true),
};

export const parts = {
  lobbyIndex: IndexPage,
};
