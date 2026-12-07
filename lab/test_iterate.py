# Checks iterate.py's runner: a variant as saved to lab2.json holds every option it ran with, so a later
# regeneration reruns it to the same layout. Run: python test_iterate.py
import iterate as it


def rerun(variant, steps=30):
    """The job a run makes for `variant` on the grid, and the same job again from the options it saved."""
    name, vname, saved, st, pos, *_ = it.job(('grid', 'v', {**it.parse_variant(variant), 'engine': 'python'}, steps))
    return saved, pos, it.job((name, vname, saved, st))[4]


def test_a_saved_variant_reruns_the_same():
    saved, pos, again = rerun('start=plain,compactness=0.4')
    assert (saved['start'], saved['engine']) == ('plain', 'python')
    assert again == pos


def test_the_default_start_is_saved():
    saved, pos, again = rerun('compactness=0.4')
    assert saved['start'] == 'planar'
    assert again == pos



def test_the_sort_leaves_graphs_not_run_alone():
    lab = {'graphs': {'run': {'layouts': {'tight': 1, 'balanced': 2, 'classic': 3}},
                      'kept': {'layouts': {'balanced': 1, 'classic': 2}}}}
    it.order_layouts(lab, ['run'])
    assert list(lab['graphs']['run']['layouts']) == ['classic', 'tight', 'balanced']
    assert list(lab['graphs']['kept']['layouts']) == ['balanced', 'classic']

if __name__ == '__main__':
    for name, f in list(globals().items()):
        if name.startswith('test_'): f(); print('ok', name)
