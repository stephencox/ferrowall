// views/OPNsense/Diagnostics/treeview.volt: one tab per endpoint, each answer shown as a
// tree (opnsense-treeview.js). A click opens or closes a node, a double click shows its
// children as a table, and the search marks what matches, opening only their sections.
// Clicking a tab fetches its answer again.
import AddBoxOutlinedIcon from "@mui/icons-material/AddBoxOutlined";
import IndeterminateCheckBoxOutlinedIcon from "@mui/icons-material/IndeterminateCheckBoxOutlined";
import Box from "@mui/material/Box";
import Dialog from "@mui/material/Dialog";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Tab from "@mui/material/Tab";
import Table from "@mui/material/Table";
import TableBody from "@mui/material/TableBody";
import TableCell from "@mui/material/TableCell";
import TableHead from "@mui/material/TableHead";
import TableRow from "@mui/material/TableRow";
import Tabs from "@mui/material/Tabs";
import TextField from "@mui/material/TextField";
import { useEffect, useId, useRef, useState } from "react";
import { call } from "../api";
import { useTranslations } from "../i18n";
import { useRequest } from "../request";
import { dictToTree, leafText, nodeToTable, walk, type TreeNode } from "./tree";

export interface TreeTab {
  name: string;
  caption: string;
  endpoint: string;
}

/** The stock search waits this long after the last key. */
const SEARCH_DELAY = 500;

function Nodes({
  nodes,
  open,
  selected,
  onToggle,
  onTable,
}: {
  nodes: TreeNode[];
  open: ReadonlySet<string>;
  selected: ReadonlySet<string>;
  onToggle: (node: TreeNode) => void;
  onTable: (node: TreeNode) => void;
}) {
  return (
    <Box component="ul" role="group" sx={{ listStyle: "none", pl: 2, m: 0 }}>
      {nodes.map((node) => {
        const folder = node.children !== undefined;
        const expanded = open.has(node.id);
        return (
          <li
            key={node.id}
            role="treeitem"
            tabIndex={-1}
            aria-expanded={folder ? expanded : undefined}
            aria-selected={selected.has(node.id)}
          >
            <Stack
              direction="row"
              spacing={0.5}
              sx={{
                alignItems: "center",
                cursor: folder ? "pointer" : "default",
                fontWeight: selected.has(node.id) ? "bolder" : undefined,
              }}
              onClick={() => folder && onToggle(node)}
              onDoubleClick={() => onTable(node)}
            >
              {folder &&
                (expanded ? (
                  <IndeterminateCheckBoxOutlinedIcon fontSize="inherit" />
                ) : (
                  <AddBoxOutlinedIcon fontSize="inherit" />
                ))}
              <span>{node.name}</span>
              {!folder && <strong>: {leafText(node.value)}</strong>}
            </Stack>
            {folder && expanded && (
              <Nodes
                nodes={node.children ?? []}
                open={open}
                selected={selected}
                onToggle={onToggle}
                onTable={onTable}
              />
            )}
          </li>
        );
      })}
    </Box>
  );
}

function Tree({ endpoint, fetches }: { endpoint: string; fetches: number }) {
  const t = useTranslations();
  const titleId = useId();
  const [nodes, setNodes] = useState<TreeNode[]>();
  const [open, setOpen] = useState<ReadonlySet<string>>(new Set());
  const [selected, setSelected] = useState<ReadonlySet<string>>(new Set());
  const [typed, setTyped] = useState("");
  const [table, setTable] = useState<TreeNode>();
  const first = useRef(true);
  // The tree, read again each time the page asks (`fetches`).
  const [request] = useRequest({ endpoint, fetches });
  useEffect(() => {
    call<unknown>("GET", request.endpoint).then(
      (data) => {
        const tree = dictToTree(data);
        // The first load opens a lone top-level node; later ones keep what is open.
        if (first.current && tree.length === 1 && tree[0])
          setOpen(new Set([tree[0].id]));
        first.current = false;
        setNodes(tree);
      },
      () => setNodes([]),
    );
  }, [request]);
  useEffect(() => {
    if (!nodes) return;
    const timer = setTimeout(() => {
      const term = typed.toLowerCase();
      const matched = new Set<string>();
      const opened = new Set<string>();
      walk(nodes, (node, parents) => {
        const hit =
          term !== "" &&
          (node.name.toLowerCase().includes(term) ||
            (typeof node.value === "string" &&
              node.value.toLowerCase().includes(term)));
        if (!hit) return;
        matched.add(node.id);
        if (node.children) opened.add(node.id);
        for (const parent of parents) opened.add(parent);
      });
      setSelected(matched);
      if (term !== "" || matched.size > 0) setOpen(opened);
    }, SEARCH_DELAY);
    return () => clearTimeout(timer);
    // The search runs on the tree it was typed against.
  }, [typed, nodes]);

  const toggle = (node: TreeNode) => {
    const next = new Set(open);
    if (!next.delete(node.id)) next.add(node.id);
    setOpen(next);
  };
  const shown = table && nodeToTable(table);
  return (
    <Paper variant="outlined" sx={{ p: 1 }}>
      <TextField
        size="small"
        placeholder={t("search")}
        value={typed}
        onChange={(event) => setTyped(event.target.value)}
        sx={{ m: 1 }}
      />
      <Box role="tree" sx={{ p: 1, overflowY: "auto", maxHeight: "70vh" }}>
        {nodes && (
          <Nodes
            nodes={nodes}
            open={open}
            selected={selected}
            onToggle={toggle}
            onTable={(node) => node.children && setTable(node)}
          />
        )}
      </Box>
      <Dialog
        open={shown !== undefined}
        onClose={() => setTable(undefined)}
        aria-labelledby={titleId}
        maxWidth="lg"
      >
        <DialogTitle id={titleId}>{table?.id}</DialogTitle>
        <DialogContent>
          {shown && (
            <Table size="small">
              {shown.fields.length > 0 && (
                <TableHead>
                  <TableRow>
                    <TableCell />
                    {shown.fields.map((field) => (
                      <TableCell key={field}>{field}</TableCell>
                    ))}
                  </TableRow>
                </TableHead>
              )}
              <TableBody>
                {shown.rows.map((row) => (
                  <TableRow key={row[0]}>
                    {row.map((cell, at) => (
                      <TableCell key={`${String(at)}`}>{cell}</TableCell>
                    ))}
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          )}
        </DialogContent>
      </Dialog>
    </Paper>
  );
}

export function TreeView({
  tabs,
  defaultTab,
  tab,
}: {
  tabs: TreeTab[];
  defaultTab: string;
  /** The URL's fragment, which names the tab to show. */
  tab: string;
}) {
  const named = tabs.findIndex((entry) => entry.name === (tab || defaultTab));
  const [shown, setShown] = useState(Math.max(named, 0));
  const [fetches, setFetches] = useState(0);
  const current = tabs[shown];
  return (
    <Stack spacing={2}>
      <Tabs value={shown} onChange={(_, next: number) => setShown(next)}>
        {tabs.map((entry, at) => (
          <Tab
            key={entry.name}
            label={entry.caption}
            onClick={() => at === shown && setFetches((count) => count + 1)}
          />
        ))}
      </Tabs>
      {current && (
        <Tree
          key={current.name}
          endpoint={current.endpoint}
          fetches={fetches}
        />
      )}
    </Stack>
  );
}
