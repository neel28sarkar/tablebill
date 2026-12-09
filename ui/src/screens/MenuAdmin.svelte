<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from '../lib/api';
  import { fail, toast } from '../lib/app.svelte';
  import { rupees, fromPaise, toPaise } from '../lib/format';
  import Icon from '../components/Icon.svelte';
  import Dialog from '../components/Dialog.svelte';
  import Switch from '../components/Switch.svelte';
  import AddonsEditor from '../components/AddonsEditor.svelte';

  let categories = $state<any[]>([]);
  let items = $state<any[]>([]);
  let cat = $state<number | 'all' | 'none'>('all');
  let q = $state('');
  let edit = $state<any>(null);
  let catEdit = $state<any>(null);
  let importing = $state<string | null>(null);
  let busy = $state(false);

  async function load() {
    try {
      [categories, items] = await Promise.all([api.get('/categories'), api.get('/menu?all=1')]);
    } catch (e) {
      fail(e);
    }
  }
  onMount(load);

  const shown = $derived(
    items.filter(
      (i) =>
        (cat === 'all' || (cat === 'none' ? !i.category_id : i.category_id === cat)) &&
        (!q || i.name.toLowerCase().includes(q.toLowerCase())),
    ),
  );
  const catName = (id: number | null) => categories.find((c) => c.id === id)?.name || '—';

  const addonsIn = (list: any[] = []) => list.map((a) => ({ name: a.name, price: fromPaise(a.price) }));
  /** Rows → [{name, price}] in paise; null if a price is wrong. */
  function addonsOut(list: any[]): any[] | null {
    const out = [];
    for (const a of list.filter((a) => a.name.trim() || a.price !== '')) {
      const price = toPaise(a.price || '0');
      if (price === null || !a.name.trim()) return null;
      out.push({ name: a.name.trim(), price });
    }
    return out;
  }
  function newItem() {
    edit = {
      id: 0,
      name: '',
      code: '',
      veg: true,
      category_id: typeof cat === 'number' ? cat : categories[0]?.id ?? null,
      active: true,
      sort: 0,
      portions: [{ name: '', price: '' }],
      addons: [],
    };
  }
  function editItem(i: any) {
    edit = { ...i, portions: i.portions.map((p: any) => ({ name: p.name, price: fromPaise(p.price) })), addons: addonsIn(i.addons) };
  }
  async function saveItem() {
    const portions = edit.portions
      .filter((p: any) => p.name || p.price !== '')
      .map((p: any) => ({ name: p.name.trim(), price: toPaise(p.price) }));
    if (!portions.length || portions.some((p: any) => p.price === null)) return toast('Check the prices', 'error');
    const addons = addonsOut(edit.addons || []);
    if (addons === null) return toast('Each extra needs a name and a price', 'error');
    busy = true;
    try {
      await api.post('/menu', { ...edit, portions, addons, veg: edit.veg === '' ? null : edit.veg });
      edit = null;
      toast('Saved', 'ok');
      load();
    } catch (e) {
      fail(e);
    } finally {
      busy = false;
    }
  }
  async function removeItem() {
    if (!confirm(`Remove “${edit.name}” from the menu?`)) return;
    try {
      await api.del('/menu/' + edit.id);
      edit = null;
      load();
    } catch (e) {
      fail(e);
    }
  }
  async function saveCat() {
    const addons = addonsOut(catEdit.addons || []);
    if (addons === null) return toast('Each extra needs a name and a price', 'error');
    try {
      await api.post('/categories', { ...catEdit, addons });
      catEdit = null;
      load();
    } catch (e) {
      fail(e);
    }
  }
  async function removeCat() {
    try {
      await api.del('/categories/' + catEdit.id);
      catEdit = null;
      cat = 'all';
      load();
    } catch (e) {
      fail(e);
    }
  }
  async function doImport() {
    busy = true;
    try {
      const r = await api.post('/menu/import', { csv: importing });
      toast(`${r.imported} items imported`, 'ok');
      importing = null;
      load();
    } catch (e) {
      fail(e);
    } finally {
      busy = false;
    }
  }
  async function readFile(e: Event) {
    const f = (e.target as HTMLInputElement).files?.[0];
    if (f) importing = await f.text();
  }
  const sample =
    'Category,Item,Portion,Price,Veg,Code\nStarters,Paneer Tikka,,260,veg,PT\nMains,Butter Chicken,Half,220,non-veg,BC\nMains,Butter Chicken,Full,380,non-veg,BC\nBeverages,Masala Chai,,30,veg,MC';
</script>

<div class="layout">
  <aside class="cats" data-tour="menu-categories">
    <div class="row" style="padding:0 8px 8px"><h3 class="grow">Categories</h3>
      <button class="btn ghost icon" title="Add category" onclick={() => (catEdit = { id: 0, name: '', sort: categories.length, active: true, addons: [] })}><Icon name="plus" /></button>
    </div>
    <button class="cat" class:on={cat === 'all'} onclick={() => (cat = 'all')}>All items <span class="faint">{items.length}</span></button>
    {#each categories as c (c.id)}
      <div class="cat-row">
        <button class="cat" class:on={cat === c.id} onclick={() => (cat = c.id)}>{c.name} <span class="faint">{items.filter((i) => i.category_id === c.id).length}</span></button>
        <button class="btn ghost icon edit" title="Rename, or set extras for the whole category" onclick={() => (catEdit = { ...c, addons: addonsIn(c.addons) })}><Icon name="edit" size={15} /></button>
      </div>
    {/each}
  </aside>

  <section class="main">
    <header class="top">
      <h1 class="grow">Menu</h1>
      <input class="field" style="width:min(220px,40vw)" placeholder="Search" bind:value={q} />
      <button class="btn" data-tour="menu-import" title="Import a menu from Excel / Google Sheets (CSV)" onclick={() => (importing = '')}><Icon name="upload" />Import</button>
      <button class="btn primary" data-tour="menu-add" title="Add a new item to the menu" onclick={newItem}><Icon name="plus" />Add item</button>
    </header>
    <div class="card">
      {#if shown.length}
        <table class="tbl">
          <thead><tr><th>Item</th><th class="hide-sm">Category</th><th>Price</th><th class="r hide-sm">Code</th></tr></thead>
          <tbody>
            {#each shown as i (i.id)}
              <tr class="click" class:off={!i.active} onclick={() => editItem(i)}>
                <td>
                  <span class="row">{#if i.veg !== null}<span class="veg" class:non={i.veg === false}></span>{/if}{i.name}{#if !i.active}<span class="badge">Hidden</span>{/if}</span>
                </td>
                <td class="hide-sm muted">{catName(i.category_id)}</td>
                <td class="num">{i.portions.map((p: any) => (p.name ? `${p.name} ${rupees(p.price)}` : rupees(p.price))).join(' · ')}</td>
                <td class="r mono faint hide-sm">{i.code}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      {:else}
        <div class="empty">
          <div class="big">📖</div>
          <p>No items yet. Add them one by one, or import your whole menu from Excel / Google Sheets (CSV).</p>
          <div class="row" style="justify-content:center"><button class="btn" onclick={() => (importing = sample)}>Import</button><button class="btn primary" onclick={newItem}>Add item</button></div>
        </div>
      {/if}
    </div>
  </section>
</div>

{#if edit}
  <Dialog title={edit.id ? 'Edit item' : 'New item'} onclose={() => (edit = null)}>
    <div class="stack">
      <label class="lbl"><span>Name</span><input class="field" bind:value={edit.name} placeholder="e.g. Paneer Butter Masala" /></label>
      <div class="grid2">
        <label class="lbl"><span>Category</span>
          <select class="field" bind:value={edit.category_id}>
            <option value={null}>None</option>
            {#each categories as c}<option value={c.id}>{c.name}</option>{/each}
          </select>
        </label>
        <label class="lbl"><span>Short code (optional)</span><input class="field mono" bind:value={edit.code} maxlength="8" placeholder="PBM" /></label>
      </div>
      <div class="lbl"><span>Type</span>
        <div class="seg">
          <button class:on={edit.veg === true} onclick={() => (edit.veg = true)}><span class="veg"></span> Veg</button>
          <button class:on={edit.veg === false} onclick={() => (edit.veg = false)}><span class="veg non"></span> Non-veg</button>
          <button class:on={edit.veg === null || edit.veg === ''} onclick={() => (edit.veg = null)}>Don't show</button>
        </div>
      </div>
      <div class="lbl">
        <span>Price{edit.portions.length > 1 ? 's by portion' : ''}</span>
        {#each edit.portions as p, i}
          <div class="row">
            {#if edit.portions.length > 1}<input class="field" style="flex:1" bind:value={p.name} placeholder="Portion e.g. Half" maxlength="20" />{/if}
            <div class="money" style="width:140px"><span>₹</span><input class="field num" inputmode="decimal" bind:value={p.price} placeholder="0" /></div>
            {#if edit.portions.length > 1}<button class="btn ghost icon" onclick={() => edit.portions.splice(i, 1)}><Icon name="close" /></button>{/if}
          </div>
        {/each}
        <button class="btn ghost" style="align-self:flex-start" onclick={() => {
          if (edit.portions.length === 1 && !edit.portions[0].name) edit.portions[0].name = 'Half';
          edit.portions.push({ name: edit.portions.length === 1 ? 'Full' : '', price: '' });
        }}><Icon name="plus" />Add portion (Half / Full, Small / Large…)</button>
      </div>
      <AddonsEditor bind:list={edit.addons} hint="Shown as tick-boxes when this item is added to an order. Extras set on the category are offered too." />
      <Switch bind:checked={edit.active} label="Show on the menu" />
    </div>
    {#snippet footer()}
      {#if edit.id}<button class="btn danger" onclick={removeItem}><Icon name="trash" />Remove</button><span class="spacer"></span>{/if}
      <button class="btn" onclick={() => (edit = null)}>Cancel</button>
      <button class="btn primary" disabled={!edit.name || busy} onclick={saveItem}>Save</button>
    {/snippet}
  </Dialog>
{/if}

{#if catEdit}
  <Dialog title={catEdit.id ? 'Edit category' : 'New category'} onclose={() => (catEdit = null)}>
    <div class="stack">
      <label class="lbl"><span>Name</span><input class="field" bind:value={catEdit.name} placeholder="e.g. Starters" /></label>
      <AddonsEditor bind:list={catEdit.addons} hint="Offered on every item in this category, e.g. Extra cheese on all pizzas." />
    </div>
    {#snippet footer()}
      {#if catEdit.id}<button class="btn danger" onclick={removeCat}>Delete</button><span class="spacer"></span>{/if}
      <button class="btn" onclick={() => (catEdit = null)}>Cancel</button>
      <button class="btn primary" disabled={!catEdit.name} onclick={saveCat}>Save</button>
    {/snippet}
  </Dialog>
{/if}

{#if importing !== null}
  <Dialog title="Import menu" wide onclose={() => (importing = null)}>
    <div class="stack">
      <p>Make a sheet in Excel or Google Sheets with these columns, then <b>File → Download / Save as → CSV</b>. Rows with the same Category and Item become one item with several portions.</p>
      <pre class="mono small sample">{sample}</pre>
      <label class="btn" style="align-self:flex-start"><Icon name="upload" />Choose CSV file<input type="file" accept=".csv,text/csv" class="hidden" onchange={readFile} /></label>
      <textarea class="field mono small" rows="8" bind:value={importing} placeholder="…or paste the rows here"></textarea>
    </div>
    {#snippet footer()}
      <button class="btn" onclick={() => (importing = null)}>Cancel</button>
      <button class="btn primary" disabled={!importing || busy} onclick={doImport}>Import</button>
    {/snippet}
  </Dialog>
{/if}

<style>
  .layout {
    display: flex;
    height: 100%;
    min-height: 0;
  }
  .cats {
    width: 210px;
    flex: none;
    padding: 24px 8px;
    border-right: 1px solid var(--border);
    overflow: auto;
  }
  .cat-row {
    display: flex;
    align-items: center;
  }
  .cat-row .edit {
    opacity: 0;
  }
  .cat-row:hover .edit {
    opacity: 1;
  }
  .cat {
    flex: 1;
    display: flex;
    justify-content: space-between;
    width: 100%;
    text-align: left;
    padding: 8px 12px;
    border: none;
    background: none;
    border-radius: var(--r-md);
    cursor: pointer;
  }
  .cat:hover {
    background: var(--surface-hover);
  }
  .cat.on {
    background: var(--nav-active);
    font-weight: 600;
  }
  .main {
    flex: 1;
    min-width: 0;
    overflow: auto;
    padding: 24px 28px 40px;
  }
  .top {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 14px;
    flex-wrap: wrap;
  }
  tr.off td {
    opacity: 0.55;
  }
  .sample {
    background: var(--surface-2);
    padding: 10px 12px;
    border-radius: var(--r-md);
    overflow: auto;
    margin: 0;
  }
  .money {
    position: relative;
  }
  .money span {
    position: absolute;
    left: 10px;
    top: 50%;
    transform: translateY(-50%);
    color: var(--text-3);
  }
  .money input {
    padding-left: 24px;
  }
  @media (max-width: 760px) {
    .cats {
      display: none;
    }
    .main {
      padding: 16px 12px;
    }
    .hide-sm {
      display: none;
    }
  }
</style>
