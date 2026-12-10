// www/js/widgets/Certificates.js: the CAs and certificates not hidden, by expiry, each with
// its state (expired: red and unlocked; under 14 days: amber; else green), its common name
// and its expiry, every three minutes. A certificate without an expiry (a signing request)
// shows none and goes last, where stock prints "Expires in NaN days, Invalid Date".
import LockIcon from "@mui/icons-material/Lock";
import LockOpenIcon from "@mui/icons-material/LockOpen";
import Box from "@mui/material/Box";
import Link from "@mui/material/Link";
import { call } from "../../api";
import { decodeEntities } from "../../html";
import { TableWidget } from "../TableWidget";
import {
  useWidgetLoad,
  type WidgetOption,
  type WidgetProps,
  type WidgetType,
} from "../Widget";
import { keyer } from "../../unique";

const CAS = "/api/trust/ca/search";
const CERTS = "/api/trust/cert/search";
const DAY = 1000 * 60 * 60 * 24;

type Item = Record<string, unknown>;

function text(value: unknown): string {
  return typeof value === "string" || typeof value === "number"
    ? decodeEntities(String(value))
    : "";
}

const rowsOf = (answer: unknown): Item[] => {
  const rows = (answer as { rows?: unknown } | undefined)?.rows;
  return Array.isArray(rows) ? (rows as Item[]) : [];
};

function options(
  translations: Record<string, string>,
  answer?: unknown,
): Record<string, WidgetOption> {
  const [cas, certs] = Array.isArray(answer) ? (answer as unknown[]) : [];
  return {
    hiddenItems: {
      title: translations.hiddenitems,
      type: "select_multiple",
      options: [
        ...rowsOf(cas).map((ca) => ({
          value: text(ca.uuid),
          label: text(ca.descr),
        })),
        ...rowsOf(certs).map((cert) => ({
          value: text(cert.uuid),
          label: text(cert.commonname) || text(cert.descr),
        })),
      ],
      default: [],
    },
  };
}

function CertificatesWidget({ config, translations, tick }: WidgetProps) {
  const data = useWidgetLoad(tick, "certificates", async () => ({
    cas: rowsOf(await call<unknown>("GET", CAS)),
    certs: rowsOf(await call<unknown>("GET", CERTS)),
    // Days are counted from when the answer came, as stock counts them on its tick.
    now: Date.now(),
  }));
  if (!data) return null;
  const hidden = Array.isArray(config.hiddenItems)
    ? config.hiddenItems.map(String)
    : [];
  const { now } = data;
  const listed = [
    ...data.cas.map((item) => ({ item, kind: "ca" })),
    ...data.certs.map((item) => ({ item, kind: "cert" })),
  ]
    .filter(({ item }) => !hidden.includes(text(item.uuid)))
    .map(({ item, kind }) => {
      const validTo = new Date(Number.parseInt(text(item.valid_to), 10) * 1000);
      return { item, kind, validTo, known: !Number.isNaN(validTo.getTime()) };
    })
    .sort((a, b) =>
      a.known && b.known
        ? a.validTo.getTime() - b.validTo.getTime()
        : Number(a.known === false) - Number(b.known === false),
    );
  if (listed.length === 0) return <Box>{translations.noitems}</Box>;
  const key = keyer();
  return (
    <TableWidget
      headerless
      rows={listed.map(({ item, kind, validTo, known }) => {
        const remaining = known
          ? Math.max(0, Math.ceil((validTo.getTime() - now) / DAY))
          : Infinity;
        const expired = remaining === 0;
        const colour = expired
          ? "error"
          : remaining < 14
            ? "warning"
            : "success";
        const state = expired ? translations.expired : translations.valid;
        const Icon = expired ? LockOpenIcon : LockIcon;
        const day = validTo.toLocaleDateString(undefined);
        const uuid = text(item.uuid);
        const target = uuid.includes("-") ? "edit" : "search";
        return {
          key: key(`${kind} ${uuid}`),
          cells: {
            item: (
              <div>
                <Icon
                  color={colour}
                  titleAccess={state}
                  sx={{ fontSize: 14, mr: 1, verticalAlign: "middle" }}
                />
                <Link
                  href={`/ui/trust/${kind}#${target}=${encodeURIComponent(uuid)}`}
                  target="_blank"
                  rel="noopener noreferrer"
                >
                  {text(item.descr)}
                </Link>
                {text(item.commonname) && (
                  <Box sx={{ mt: 0.5 }}>{text(item.commonname)}</Box>
                )}
                {known && (
                  <Box sx={{ my: 0.5 }}>
                    {expired
                      ? `${translations.expiredon ?? ""} ${day}`
                      : `${translations.expiresin ?? ""} ${remaining} ${translations.days ?? ""}, ${day}`}
                  </Box>
                )}
              </div>
            ),
          },
        };
      })}
    />
  );
}

export const Certificates: WidgetType = {
  component: CertificatesWidget,
  tickTimeout: 180,
  maxHeight: 650,
  options,
  optionsFrom: [CAS, CERTS],
};
