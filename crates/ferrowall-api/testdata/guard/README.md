A small installed OPNsense tree for the update guard's tests (`src/guard/`), shaped as
`/usr/local`: stand-ins for two modules' controllers, forms, models and views (Cron, and IDS
for a module directory in capitals) and one legacy page. Only the references the guard
reads (model class names, `getForm()`, `pick()`, `/api/` URLs) matter.
