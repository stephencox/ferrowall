// The rule dialogs' network and port pickers, as `replaceInputWithSelector()` builds them over
// the `net_selector` and `port_selector` fields: the options of `list_network_select_options`
// or `list_port_select_options` (aliases, then networks or well-known ports), grouped, with a
// typed value allowed ("Single host or Network", "Single port or range"). With `multiple`,
// a single host, network or `any` isn't combined with anything else.
import Autocomplete from "@mui/material/Autocomplete";
import TextField from "@mui/material/TextField";
import { useEffect, useState } from "react";
import { call } from "../api";

/** A list endpoint's answer: the typed entry's label, then each group's label and items. */
export interface SelectOptions {
  single?: { label: string };
  [group: string]:
    | { label: string; items?: Record<string, string> | [] }
    | undefined;
}

interface Choice {
  value: string;
  label: string;
  group: string;
}

/** Each group's items, in the answer's order, the typed entry left out. */
export function choices(options: SelectOptions | undefined): Choice[] {
  if (!options) return [];
  const found: Choice[] = [];
  for (const [key, group] of Object.entries(options)) {
    if (key === "single" || !group) continue;
    const items = Array.isArray(group.items) ? {} : (group.items ?? {});
    for (const [value, label] of Object.entries(items))
      found.push({ value, label, group: group.label });
  }
  return found;
}

/** What a multiple pick keeps when `next` follows `previous`: `any` or a typed value (one
 * that is no listed option) stands alone, the newest of them winning. */
export function single(
  previous: string[],
  next: string[],
  listed: (value: string) => boolean,
): string[] {
  const alone = (value: string) => value === "any" || !listed(value);
  const added = next.filter((value) => !previous.includes(value));
  const newest = added[added.length - 1];
  if (newest !== undefined && alone(newest)) return [newest];
  if (next.length > 1) return next.filter((value) => !alone(value));
  return next;
}

/** Loads both option lists once, as the stock page does when it opens. */
export function useSelectOptions(base: string) {
  const [networks, setNetworks] = useState<SelectOptions>();
  const [ports, setPorts] = useState<SelectOptions>();
  useEffect(() => {
    call<SelectOptions>("GET", `${base}list_network_select_options`).then(
      setNetworks,
      () => undefined,
    );
    call<SelectOptions>("GET", `${base}list_port_select_options`).then(
      setPorts,
      () => undefined,
    );
  }, [base]);
  return { networks, ports };
}

interface Props {
  options: SelectOptions | undefined;
  value: string;
  multiple: boolean;
  label?: string;
  placeholder?: string;
  onChange: (value: string) => void;
}

export function NetworkSelect({
  options,
  value,
  multiple,
  label,
  placeholder,
  onChange,
}: Props) {
  const listed = choices(options);
  const known = (item: string) =>
    listed.some((choice) => choice.value === item);
  const labelOf = (item: string) =>
    listed.find((choice) => choice.value === item)?.label ?? item;
  const selected = value === "" ? [] : value.split(",");
  const typedLabel = options?.single?.label ?? "";
  // What is typed and not yet picked: kept when the field is left, as the stock picker's
  // "Single host or Network" input keeps what was typed in it.
  const [typed, setTyped] = useState("");
  if (multiple)
    return (
      <Autocomplete
        multiple
        freeSolo
        size="small"
        options={listed.map((choice) => choice.value)}
        groupBy={(item) =>
          listed.find((choice) => choice.value === item)?.group ?? typedLabel
        }
        getOptionLabel={labelOf}
        value={selected}
        inputValue={typed}
        onInputChange={(_, text) => setTyped(text)}
        onChange={(_, next) =>
          onChange(single(selected, next, known).join(","))
        }
        onBlur={() => {
          const pending = typed.trim();
          if (pending === "") return;
          setTyped("");
          onChange(single(selected, [...selected, pending], known).join(","));
        }}
        renderInput={(params) => (
          <TextField
            {...params}
            label={label}
            placeholder={placeholder ?? typedLabel}
          />
        )}
      />
    );
  return (
    <Autocomplete
      freeSolo
      size="small"
      options={listed.map((choice) => choice.value)}
      groupBy={(item) =>
        listed.find((choice) => choice.value === item)?.group ?? typedLabel
      }
      getOptionLabel={labelOf}
      value={value}
      onChange={(_, next) => onChange(next ?? "")}
      onInputChange={(_, text, reason) => {
        // what is typed is the value, a listed one included; a pick arrives as onChange
        if (reason === "input") onChange(text);
      }}
      renderInput={(params) => (
        <TextField
          {...params}
          label={label}
          placeholder={placeholder ?? typedLabel}
        />
      )}
    />
  );
}
