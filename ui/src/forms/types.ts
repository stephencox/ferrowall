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
  /** Starts closed (its header opens it). */
  collapse?: Flag;
  /** A plain title: never closed. */
  static?: Flag;
  children: FieldDefinition[];
}

/** A tab as 26.7.10's `parseFormNode()` gives it: its id and title with its own form, or
 * with its subtabs, each a form with its own id and title. */
export type Tab = FormDefinition & {
  tab_id: string;
  tab_descr: string;
  subtabs?: (FormDefinition & { tab_id: string; tab_descr: string })[];
};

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
  /** Help shown over the heading (a view's `headerFormatters` tooltip). */
  help?: string;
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
