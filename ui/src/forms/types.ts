// The shapes the server's /ferrowall/forms gives: ControllerBase::getForm() and
// getFormGrid() of the installed form XML.

/**
 * A form property PHP gives as text when set and `false` when not; "set" is a non-empty
 * text other than "false" and "0", as the Volt templates test it.
 */
export type Flag = string | boolean;

export function isSet(flag: Flag | undefined): boolean {
  return typeof flag === "string"
    ? flag !== "" && flag !== "false" && flag !== "0"
    : flag === true;
}

export interface FieldDefinition {
  id: string;
  type: string;
  label?: string;
  help: Flag;
  hint: Flag;
  advanced: Flag;
  style: Flag;
  readonly: Flag;
  allownew: Flag;
  height?: string;
  separator?: string;
}

export interface Section {
  type: string | false;
  label?: string;
  /** The header's `style`: classes a page's rule may show or hide the whole section by. */
  style?: string | false;
  advanced?: Flag;
  collapse?: Flag;
  children: FieldDefinition[];
}

/** A tab: its id, its title and its form; or its id, title and subtabs. */
export type Tab =
  | [string, string, FormDefinition]
  | { 0: string; 1: string; subtabs: FormDefinition };

export interface FormDefinition {
  sections: Section[];
  advanced: boolean;
  help: boolean;
  tabs?: Tab[];
}

export interface GridColumn {
  "column-id": string;
  label: string;
  type: string;
  visible: string;
  sortable: string;
  identifier: string;
  formatter?: string;
  width?: string;
  /** The modes a column shows for (`grid_view/mode`), as the Virtual IPs grid reads it. */
  mode?: string;
}

export interface FormGrid {
  edit_dialog_id: string;
  table_id: string;
  fields: GridColumn[];
}

export interface Option {
  value: string;
  label: string;
  optgroup: string;
}

/** A field's value: text, the selected option keys, or a checkbox's state. */
export type FieldValue = string | string[] | boolean;
