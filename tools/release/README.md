# Carrying an OPNsense release

ferrowall targets one OPNsense release at a time. Moving it to the next one is done on the
throwaway VM (`~/vm/opn-26.7/scratch.sh`, never the reference VM), in this order.

1. **Archive the old box's GUI.** Boot the throwaway on its golden and archive what the GUI
   is made of, with the package list:

       echo 'cd / && ls -d usr/local/opnsense usr/local/www usr/local/etc/inc \
         usr/local/etc/config.xml.sample usr/local/share/locale/de_DE usr/local/etc/rc.d \
         2>/dev/null | xargs tar -cf -' | ssh -p 10122 root@127.0.0.1 sh | gzip > gui-OLD.tar.gz
       echo 'pkg info' | ssh -p 10122 root@127.0.0.1 sh > pkg-OLD.txt

2. **Update it** with the stock firmware update (`configctl firmware update`, as the GUI's
   Update button does). The lab has no WAN, so for the update only point
   `/etc/resolv.conf` at the user-mode network's resolver (`nameserver 10.0.2.3`); the
   reboot writes it back. Once the box is up on the new version, archive it the same way
   (`gui-NEW.tar.gz`, `pkg-NEW.txt`), shut it down, and make its disk the new golden
   (`~/vm/opn-26.7/make-golden-*.sh`).

3. **List the changes.** `sh tools/release/gui_diff.sh gui-OLD.tar.gz gui-NEW.tar.gz` names
   every changed file and the ferrowall files that port it. Its output becomes
   `docs/releases/<version>.md`, the checklist every later step fills in.

4. **Refresh the copies** of the box's model definitions, forms and menus under
   `crates/*/testdata/` from the new archive.

5. **Re-record everything** on the new golden: `record.sh configd` first (the model
   recorders answer configd from its files), then every other `tools/goldens/record.sh`
   mode and the other model recorders (`tools/goldens/README.md`), then every HTTP case with
   `tools/goldens/rerecord.sh <state>` for each state in `recipes.txt`, and the legacy
   pages' cases with `legacy.sh`. A recording that changed is a failing test: port the
   change, or, when the release diff has nothing that explains it, re-record that prefix
   alone after a reset before believing it.

6. **Compare.** Deploy ferrowall to the throwaway and run every parity set
   (`tools/parity/README.md`): the pages, the API sets with `--verify-config`, and the menus.

7. **Close the checklist.** Every row of `docs/releases/<version>.md` names the commit that
   carried it or why it changes nothing ferrowall answers.

`test_gui_diff.sh` checks `gui_diff.sh` on archives of its own; `tools/ci-local.sh` runs it.
