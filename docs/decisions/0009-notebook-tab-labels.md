# 0009 Give the notebook its tab labels after inserting the page

**Decision.** A tab is added with `append_page(child, None)` and its label is set right after with `set_tab_label`. Never pass the label to `append_page` or `insert_page`.

**Why.** In GTK 4.24.1, a label passed at insertion is stored by `GtkNotebookPage` with `g_set_object`, so the page owns a reference (`gtknotebook.c`, page `set_property`). When the page is removed, `gtk_notebook_remove_tab_label` unparents the label and sets the pointer to NULL without dropping that reference. Every tab label, with its close button and title, stayed in memory: about 7 KB for every window or tab closed, growing without limit. `set_tab_label` stores the label without the extra reference, so unparenting frees it.

**How it was found.** An 800-window soak grew RSS linearly by 7.3 KB a window. heaptrack runs of 100 and 300 windows pointed at the tab label. Weak references showed windows, notebooks, pages and tab contents finalized, but no tab label did. With this change all of them finalize and the same soak stays flat (69.63 MB at 100 windows, 69.72 MB at 800).

**Revisit if** GTK fixes the reference in `gtk_notebook_remove_tab_label`; this order stays correct either way.
