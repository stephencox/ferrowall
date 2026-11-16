// Generated from the guest's 26.7 dialog forms (ControllerBase::getFormGrid): bootgrid columns.
export const gridColumns = {
 "Routing/dialogEditGateway": [
  {
   "id": "disabled",
   "label": "Disabled",
   "visible": true,
   "sortable": true,
   "type": "boolean",
   "width": "100",
   "formatter": "rowtoggle"
  },
  {
   "id": "name",
   "label": "Name",
   "visible": true,
   "sortable": true,
   "type": "string",
   "formatter": "nameformatter"
  },
  {
   "id": "interface",
   "label": "Interface",
   "visible": true,
   "sortable": true,
   "type": "string",
   "formatter": "interfaceformatter"
  },
  {
   "id": "ipprotocol",
   "label": "Address Family",
   "visible": true,
   "sortable": true,
   "type": "string",
   "formatter": "protocolformatter"
  },
  {
   "id": "priority",
   "label": "Priority",
   "visible": true,
   "sortable": true,
   "type": "string",
   "formatter": "priorityformatter"
  },
  {
   "id": "gateway",
   "label": "IP Address",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "fargw",
   "label": "Far Gateway",
   "visible": false,
   "sortable": true,
   "type": "boolean",
   "formatter": "boolean"
  },
  {
   "id": "monitor_disable",
   "label": "Disable Gateway Monitoring",
   "visible": false,
   "sortable": true,
   "type": "boolean",
   "formatter": "boolean"
  },
  {
   "id": "monitor_noroute",
   "label": "Disable Host Route",
   "visible": false,
   "sortable": true,
   "type": "boolean",
   "formatter": "boolean"
  },
  {
   "id": "monitor_killstates",
   "label": "Failover States",
   "visible": false,
   "sortable": true,
   "type": "boolean",
   "formatter": "boolean"
  },
  {
   "id": "monitor_killstates_priority",
   "label": "Failback States",
   "visible": false,
   "sortable": true,
   "type": "boolean",
   "formatter": "boolean"
  },
  {
   "id": "monitor",
   "label": "Monitor IP",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "force_down",
   "label": "Mark Gateway as Down",
   "visible": false,
   "sortable": true,
   "type": "boolean",
   "formatter": "boolean"
  },
  {
   "id": "nosync",
   "label": "Disable HA sync",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "weight",
   "label": "Weight",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "latencylow",
   "label": "Latency Low Threshold",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "latencyhigh",
   "label": "Latency High Threshold",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "losslow",
   "label": "Packet Loss Low Threshold",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "losshigh",
   "label": "Packet Loss High Threshold",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "interval",
   "label": "Probe Interval",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "time_period",
   "label": "Time Period",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "loss_interval",
   "label": "Loss Interval",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "data_length",
   "label": "Data Length",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "delay",
   "label": "RTT",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "stddev",
   "label": "RTTd",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "loss",
   "label": "Loss",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "status",
   "label": "Status",
   "visible": true,
   "sortable": true,
   "type": "string",
   "formatter": "statusformatter"
  },
  {
   "id": "descr",
   "label": "Description",
   "visible": true,
   "sortable": true,
   "type": "string",
   "formatter": "descriptionFormatter"
  }
 ],
 "Routing/dialogEditGatewayGroup": [
  {
   "id": "name",
   "label": "Name",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "gateways",
   "label": "Gateways",
   "visible": true,
   "sortable": true,
   "type": "string",
   "formatter": "gateways"
  },
  {
   "id": "item",
   "label": "Tier 1",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "item2",
   "label": "Tier 2",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "item3",
   "label": "Tier 3",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "item4",
   "label": "Tier 4",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "item5",
   "label": "Tier 5",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "trigger",
   "label": "Trigger Level",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "poolopts",
   "label": "Pool Options",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "descr",
   "label": "Description",
   "visible": true,
   "sortable": true,
   "type": "string"
  }
 ],
 "Routes/dialogEditRoute": [
  {
   "id": "enabled",
   "label": "Enabled",
   "visible": true,
   "sortable": true,
   "type": "boolean",
   "width": "100",
   "formatter": "rowtoggle"
  },
  {
   "id": "network",
   "label": "Network Address",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "gateway",
   "label": "Gateway",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "descr",
   "label": "Description",
   "visible": true,
   "sortable": true,
   "type": "string"
  }
 ],
 "Auth/dialogUser": [
  {
   "id": "name",
   "label": "Username",
   "visible": true,
   "sortable": true,
   "type": "string",
   "formatter": "username"
  },
  {
   "id": "group_memberships",
   "label": "Group membership",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "descr",
   "label": "Full name",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "scope",
   "label": "Defined By",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "uid",
   "label": "UID",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "disabled",
   "label": "Disabled",
   "visible": false,
   "sortable": true,
   "type": "boolean",
   "formatter": "boolean"
  },
  {
   "id": "scrambled_password",
   "label": "Scrambled Password",
   "visible": false,
   "sortable": true,
   "type": "boolean",
   "formatter": "boolean"
  },
  {
   "id": "email",
   "label": "E-mail",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "comment",
   "label": "Comment",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "landing_page",
   "label": "Preferred landing page",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "language",
   "label": "Language",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "shell",
   "label": "Login shell",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "expires",
   "label": "Expiration date",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "priv",
   "label": "Privileges",
   "visible": false,
   "sortable": true,
   "type": "string"
  }
 ],
 "Auth/dialogGroup": [
  {
   "id": "name",
   "label": "Group name",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "priv",
   "label": "Privileges",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "member",
   "label": "Members",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "description",
   "label": "Description",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "scope",
   "label": "Defined By",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "gid",
   "label": "GID",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "source_networks",
   "label": "Source Networks",
   "visible": true,
   "sortable": true,
   "type": "string"
  }
 ],
 "Auth/dialogPriv": [
  {
   "id": "id",
   "label": "Id",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "name",
   "label": "Name",
   "visible": true,
   "sortable": true,
   "type": "string",
   "formatter": "lines"
  },
  {
   "id": "match",
   "label": "Match",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "users",
   "label": "Users",
   "visible": true,
   "sortable": true,
   "type": "string",
   "formatter": "count"
  },
  {
   "id": "groups",
   "label": "Groups",
   "visible": true,
   "sortable": true,
   "type": "string",
   "formatter": "count"
  }
 ],
 "Core/tunable": [
  {
   "id": "tunable",
   "label": "Tunable",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "type",
   "label": "Type",
   "visible": true,
   "sortable": true,
   "type": "string",
   "formatter": "tunable_type"
  },
  {
   "id": "value",
   "label": "Value",
   "visible": true,
   "sortable": true,
   "type": "string",
   "formatter": "tunable_value"
  },
  {
   "id": "default_value",
   "label": "Default",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "descr",
   "label": "Description",
   "visible": true,
   "sortable": true,
   "type": "string"
  }
 ],
 "Core/snapshot": [
  {
   "id": "uuid",
   "label": "UUID",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "name",
   "label": "Name",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "active",
   "label": "Active",
   "visible": true,
   "sortable": true,
   "type": "string",
   "formatter": "active"
  },
  {
   "id": "mountpoint",
   "label": "Mountpoint",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "size",
   "label": "Size",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "created",
   "label": "Created",
   "visible": true,
   "sortable": true,
   "type": "string",
   "formatter": "timestamp"
  }
 ],
 "Trust/dialogCa": [
  {
   "id": "action",
   "label": "Method",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "descr",
   "label": "Description",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "key_type",
   "label": "Key type",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "digest",
   "label": "Digest Algorithm",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "caref",
   "label": "Issuer",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "lifetime",
   "label": "Lifetime (days)",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "country",
   "label": "Country Code",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "state",
   "label": "State or Province",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "city",
   "label": "City",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "organization",
   "label": "Organization",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "organizationalunit",
   "label": "Organizational Unit",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "email",
   "label": "Email Address",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "commonname",
   "label": "Common Name",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "ocsp_uri",
   "label": "OCSP uri",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "name",
   "label": "Name",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "refcount",
   "label": "Usages",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "valid_from",
   "label": "Valid from",
   "visible": true,
   "sortable": true,
   "type": "datetime"
  },
  {
   "id": "valid_to",
   "label": "Valid to",
   "visible": true,
   "sortable": true,
   "type": "datetime"
  }
 ],
 "Trust/dialogCert": [
  {
   "id": "in_use",
   "label": "In use",
   "visible": true,
   "sortable": true,
   "type": "string",
   "formatter": "in_use"
  },
  {
   "id": "action",
   "label": "Method",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "descr",
   "label": "Description",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "cert_type",
   "label": "Type",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "private_key_location",
   "label": "Private key location",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "key_type",
   "label": "Key type",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "digest",
   "label": "Digest Algorithm",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "caref",
   "label": "Issuer",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "lifetime",
   "label": "Lifetime (days)",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "country",
   "label": "Country Code",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "state",
   "label": "State or Province",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "city",
   "label": "City",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "organization",
   "label": "Organization",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "organizationalunit",
   "label": "Organizational Unit",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "email",
   "label": "Email Address",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "commonname",
   "label": "Common Name",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "ocsp_uri",
   "label": "OCSP uri",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "altnames_dns",
   "label": "DNS domain names",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "altnames_ip",
   "label": "IP addresses",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "altnames_uri",
   "label": "URIs",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "altnames_email",
   "label": "Email addresses",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "rfc3280_purpose",
   "label": "Purpose",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "name",
   "label": "Name",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "valid_from",
   "label": "Valid from",
   "visible": true,
   "sortable": true,
   "type": "datetime"
  },
  {
   "id": "valid_to",
   "label": "Valid to",
   "visible": true,
   "sortable": true,
   "type": "datetime"
  }
 ],
 "Trust/dialogCrl": [
  {
   "id": "crlmethod",
   "label": "Method",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "caref",
   "label": "CA reference",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "descr",
   "label": "Description",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "text",
   "label": "CRL data",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "serial",
   "label": "Serial",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "lifetime",
   "label": "Lifetime (days)",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "revoked_reason_0",
   "label": "Unspecified",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "revoked_reason_1",
   "label": "Key Compromise",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "revoked_reason_2",
   "label": "CA Compromise",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "revoked_reason_3",
   "label": "Affiliation Changed",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "revoked_reason_4",
   "label": "Superseded",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "revoked_reason_5",
   "label": "Cessation of Operation",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "revoked_reason_6",
   "label": "Certificate Hold",
   "visible": true,
   "sortable": true,
   "type": "string"
  }
 ],
 "Syslog/dialogDestination": [
  {
   "id": "enabled",
   "label": "Enabled",
   "visible": true,
   "sortable": true,
   "type": "boolean",
   "formatter": "rowtoggle"
  },
  {
   "id": "transport",
   "label": "Transport",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "program",
   "label": "Applications",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "level",
   "label": "Levels",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "facility",
   "label": "Facilities",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "hostname",
   "label": "Hostname",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "port",
   "label": "Port",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "certificate",
   "label": "Certificate",
   "visible": false,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "rfc5424",
   "label": "RFC5424",
   "visible": false,
   "sortable": true,
   "type": "boolean",
   "formatter": "boolean"
  },
  {
   "id": "description",
   "label": "Description",
   "visible": true,
   "sortable": true,
   "type": "string"
  }
 ],
 "Cron/dialogEdit": [
  {
   "id": "enabled",
   "label": "Enabled",
   "visible": true,
   "sortable": true,
   "type": "boolean",
   "formatter": "rowtoggle"
  },
  {
   "id": "description",
   "label": "Description",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "command",
   "label": "Command",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "minutes",
   "label": "Minutes",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "hours",
   "label": "Hours",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "days",
   "label": "Day of the month",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "months",
   "label": "Months",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "weekdays",
   "label": "Days of the week",
   "visible": true,
   "sortable": true,
   "type": "string"
  },
  {
   "id": "parameters",
   "label": "Parameters",
   "visible": false,
   "sortable": true,
   "type": "string"
  }
 ]
};
