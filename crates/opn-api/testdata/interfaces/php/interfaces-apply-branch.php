
    if (!empty($pconfig['apply'])) {
        if (!is_subsystem_dirty('interfaces')) {
            $intput_errors[] = gettext("You have already applied your settings!");
        } else {
            if (file_exists('/tmp/.interfaces.apply')) {
                $toapplylist = unserialize(file_get_contents('/tmp/.interfaces.apply'), ['allowed_classes' => false]);
                foreach ($toapplylist as $ifapply => $ifcfgo) {
                    interface_reset($ifapply, $ifcfgo, isset($ifcfgo['enable']));
                    interface_configure(false, $ifapply, true);
                }

                system_routing_configure(false, array_keys($toapplylist));
                filter_configure();
                configd_run('webgui restart 3', true);
            }

            clear_subsystem_dirty('interfaces');
            @unlink('/tmp/.interfaces.apply');
        }
        if (!empty($ifgroup)) {
