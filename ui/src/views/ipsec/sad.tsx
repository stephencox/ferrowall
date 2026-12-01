// views/OPNsense/IPsec/sad.volt: VPN: IPsec: Security Association Database, the kernel's
// SAs (`ipsec/sad/search`), each with its tunnel's ikeid and reqid, and Drop (here
// Delete: `sad/delete`), one at a time or the selected ones.
import { ModelGrid } from "../../grid/ModelGrid";
import { useTranslations } from "../../i18n";
import { gridOf } from "./grid";
import { tunnelInfo } from "./tunnel_info";

export function IpsecSad() {
  const t = useTranslations();
  return (
    <ModelGrid
      grid={gridOf("grid-sad", [
        [
          "id",
          t("ID"),
          { identifier: "true", visible: "false", sortable: "false" },
        ],
        ["src", t("Source"), { formatter: "address" }],
        ["dst", t("Destination"), { formatter: "address" }],
        ["satype", t("Protocol")],
        ["state", t("State"), { visible: "false" }],
        ["replay", t("Replay"), { visible: "false" }],
        ["spi", t("SPI")],
        ["alg_enc", t("Enc. alg.")],
        ["alg_auth", t("Auth. alg.")],
        ["addtime_created", t("Created")],
        ["bytes_current", t("Bytes")],
        ["ikeid", t("Ikeid"), { formatter: "tunnel_info" }],
        ["reqid", t("Reqid"), { formatter: "tunnel_info" }],
      ])}
      datakey="id"
      commands={() => ["delete"]}
      formatters={{ tunnel_info: tunnelInfo }}
      endpoints={{
        search: "/api/ipsec/sad/search",
        get: "",
        del: "/api/ipsec/sad/delete/",
      }}
    />
  );
}
