# Snippet and Quicklink editor

Choose Snippets or Quicklinks from the launcher. Filter by keyword, title or value and select a title to open its template. A saved snippet supports Copy snippet. A saved Quicklink supports Copy URL or Open after expanding the query. Named arguments use one name=value pair per line. The editor never reads the system clipboard to fill template values.

Choose New for a new keyword, title and value. Save and Remove require confirmation. Saved keywords stay fixed. To change a keyword, create the replacement entry first. The editor checks for duplicate keywords and rechecks the saved entry before editing or activation. Independent changes between this check and a subsequent CLI operation are still possible. Refresh before retrying a conflict. The editor shares the CLI's file format, lock and validation.

Entries imported without keywords are visible but cannot be edited in place. Demo mode uses built-in Quicklinks and synthetic snippets, with editing, browser launches and clipboard writes disabled.
