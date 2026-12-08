<script>
    $("#grid-jobs").UIBootgrid({search: '/api/cron/settings/search_jobs/'});
    ajaxCall("/api/cron/service/reconfigure", {});
</script>
