<script lang="ts">
  // Table bookings: who is coming when, at which table; seat them when they arrive.
  import { api } from '../lib/api';
  import { fail, toast, go } from '../lib/app.svelte';
  import { ymd } from '../lib/format';
  import Icon from '../components/Icon.svelte';
  import Dialog from '../components/Dialog.svelte';

  let { tick }: { tick: number } = $props();
  let day = $state(ymd(new Date()));
  let list = $state<any[]>([]);
  let tables = $state<any[]>([]);
  let floor = $state<any[]>([]);
  let busy = $state(false);
  let edit = $state<any>(null);
  let seating = $state<any>(null);

  async function load() {
    try {
      [list, tables, floor] = await Promise.all([api.get(`/bookings?day=${day}`), api.get('/tables'), api.get('/floor')]);
    } catch (e) {
      fail(e);
    }
  }
  $effect(() => {
    tick;
    day;
    load();
  });
  $effect(() => {
    const h = (e: any) => {
      if (e.detail?.event === 'booking.updated') load();
    };
    window.addEventListener('tablebill', h);
    return () => window.removeEventListener('tablebill', h);
  });

  const waiting = $derived(list.filter((b) => b.status === 'booked'));
  const others = $derived(list.filter((b) => b.status !== 'booked'));
  const guests = $derived(waiting.reduce((a, b) => a + b.guests, 0));
  const freeTables = $derived(floor.filter((t) => !t.order_id && !t.takeaway).map((t) => t.table));

  function shift(n: number) {
    const x = new Date(day + 'T12:00:00');
    x.setDate(x.getDate() + n);
    day = ymd(x);
  }
  const dayLabel = $derived(new Date(day + 'T12:00:00').toLocaleDateString('en-IN', { weekday: 'long', day: 'numeric', month: 'long' }));
  const timeOf = (at: string) => {
    const [h, m] = at.slice(11, 16).split(':').map(Number);
    return `${((h + 11) % 12) + 1}:${String(m).padStart(2, '0')} ${h < 12 ? 'am' : 'pm'}`;
  };
  const late = (b: any) => b.status === 'booked' && new Date(b.at).getTime() < Date.now() - 15 * 60_000;

  function add() {
    const now = new Date();
    const hour = Math.min(22, Math.max(now.getHours() + 1, 12));
    edit = { id: 0, name: '', phone: '', guests: 2, date: day, time: `${String(hour).padStart(2, '0')}:00`, table_id: null, note: '' };
  }
  function change(b: any) {
    edit = { ...b, date: b.at.slice(0, 10), time: b.at.slice(11, 16) };
  }
  async function save() {
    busy = true;
    try {
      const body = { ...edit, at: `${edit.date}T${edit.time}`, table_id: edit.table_id || null, status: 'booked' };
      await api.post('/bookings', body);
      toast(edit.id ? 'Booking changed' : 'Booking added', 'ok');
      if (edit.date !== day) day = edit.date;
      edit = null;
      load();
    } catch (e) {
      fail(e);
    } finally {
      busy = false;
    }
  }
  async function setStatus(b: any, status: string) {
    try {
      await api.post(`/bookings/${b.id}/status`, { status });
      load();
    } catch (e) {
      fail(e);
    }
  }
  async function seat(b: any, tableId: number | null) {
    busy = true;
    try {
      const o = await api.post(`/bookings/${b.id}/seat`, { table_id: tableId });
      seating = null;
      go('/table/' + o.table_id);
    } catch (e) {
      fail(e);
    } finally {
      busy = false;
    }
  }
  function startSeat(b: any) {
    const tableFree = b.table_id && freeTables.some((t) => t.id === b.table_id);
    if (tableFree) seat(b, b.table_id);
    else seating = b;
  }
  const statusText: Record<string, string> = { seated: 'Seated', cancelled: 'Cancelled', no_show: 'Did not come' };
</script>

<div class="page-pad">
  <header class="top">
    <div class="grow">
      <h1>Bookings</h1>
      <p class="muted">{dayLabel} · {waiting.length} booking{waiting.length === 1 ? '' : 's'} waiting{guests ? ` · ${guests} guests` : ''}</p>
    </div>
    <div class="row">
      <button class="btn ghost icon" title="Day before" onclick={() => shift(-1)}><Icon name="back" /></button>
      <input class="field" type="date" bind:value={day} aria-label="Day" />
      <button class="btn ghost icon flip" title="Next day" onclick={() => shift(1)}><Icon name="back" /></button>
    </div>
    <button class="btn primary big" onclick={add}><Icon name="plus" />New booking</button>
  </header>

  <div class="card list">
    {#each waiting as b (b.id)}
      <div class="item">
        <div class="when"><b>{timeOf(b.at)}</b>{#if late(b)}<span class="badge warn">Late</span>{/if}</div>
        <div class="grow">
          <div><b>{b.name}</b>{` · ${b.guests} guest${b.guests === 1 ? '' : 's'}`}{#if b.table_name}{' · '}<span class="badge busy">{b.table_name}</span>{/if}</div>
          <div class="small muted">{b.phone}{b.note ? (b.phone ? ' · ' : '') + b.note : ''}</div>
        </div>
        <div class="row wrap acts">
          <button class="btn primary" disabled={busy} onclick={() => startSeat(b)} title="The guests are here: open their table"><Icon name="user" />Seat</button>
          <button class="btn" onclick={() => change(b)} title="Change"><Icon name="edit" /></button>
          {#if b.phone}<a class="btn" href={`tel:${b.phone.replace(/\s/g, '')}`} title="Call"><Icon name="phone" /></a>{/if}
          <button class="btn" onclick={() => setStatus(b, 'no_show')} title="They did not come">No-show</button>
          <button class="btn danger" onclick={() => setStatus(b, 'cancelled')} title="Cancel the booking"><Icon name="cancel" /></button>
        </div>
      </div>
    {:else}
      <div class="empty"><div class="big">📅</div><p>No bookings waiting for this day.</p></div>
    {/each}
  </div>

  {#if others.length}
    <div class="section-title" style="margin-top:18px">Done</div>
    <div class="card list">
      {#each others as b (b.id)}
        <div class="item faded">
          <div class="when">{timeOf(b.at)}</div>
          <div class="grow">{b.name} · {b.guests}{b.table_name ? ' · ' + b.table_name : ''}</div>
          <span class="badge {b.status === 'seated' ? 'ok' : 'warn'}">{statusText[b.status] || b.status}</span>
          {#if b.status !== 'seated'}<button class="btn ghost small" onclick={() => setStatus(b, 'booked')}>Undo</button>{/if}
        </div>
      {/each}
    </div>
  {/if}
</div>

{#if edit}
  <Dialog title={edit.id ? 'Change booking' : 'New booking'} onclose={() => (edit = null)}>
    <div class="stack">
      <div class="grid2">
        <label class="lbl"><span>Name</span><input class="field" bind:value={edit.name} maxlength="60" placeholder="e.g. Sharma" /></label>
        <label class="lbl"><span>Mobile</span><input class="field num" inputmode="tel" bind:value={edit.phone} maxlength="20" /></label>
      </div>
      <div class="grid3">
        <label class="lbl"><span>Date</span><input class="field" type="date" bind:value={edit.date} /></label>
        <label class="lbl"><span>Time</span><input class="field" type="time" bind:value={edit.time} /></label>
        <label class="lbl"><span>Guests</span><input class="field num" type="number" min="1" max="500" bind:value={edit.guests} /></label>
      </div>
      <label class="lbl">
        <span>Table (optional)</span>
        <select class="field" bind:value={edit.table_id}>
          <option value={null}>Choose when they arrive</option>
          {#each tables as t (t.id)}<option value={t.id}>{t.name}{t.seats ? ` · ${t.seats} chairs` : ''}{t.section ? ` · ${t.section}` : ''}</option>{/each}
        </select>
      </label>
      <label class="lbl"><span>Note</span><input class="field" bind:value={edit.note} maxlength="200" placeholder="e.g. Birthday, window seat, high chair" /></label>
      <p class="hint">A table is held for 90 minutes either side of the booking time. Booked tables show the booking on the Tables screen.</p>
    </div>
    {#snippet footer()}
      <button class="btn" onclick={() => (edit = null)}>Cancel</button>
      <button class="btn primary" disabled={busy || !edit.name.trim() || !edit.date || !edit.time} onclick={save}>Save</button>
    {/snippet}
  </Dialog>
{/if}

{#if seating}
  <Dialog title="Seat {seating.name} ({seating.guests})" onclose={() => (seating = null)}>
    {#if seating.table_name}<p class="muted">{seating.table_name} is occupied. Choose another table:</p>{:else}<p class="muted">Choose a free table:</p>{/if}
    <div class="tables">
      {#each freeTables as t (t.id)}
        <button class="btn" class:primary={t.seats >= seating.guests} disabled={busy} onclick={() => seat(seating, t.id)}>{t.name}<span class="small muted">{t.seats || ''}</span></button>
      {:else}
        <p class="muted">No table is free right now.</p>
      {/each}
    </div>
  </Dialog>
{/if}

<style>
  .page-pad {
    padding: 24px 28px 40px;
    max-width: 1000px;
  }
  @media (max-width: 760px) {
    .page-pad {
      padding: 16px 14px 24px;
    }
  }
  .top {
    display: flex;
    align-items: flex-end;
    gap: 12px;
    margin-bottom: 14px;
    flex-wrap: wrap;
  }
  .flip :global(svg) {
    transform: rotate(180deg);
  }
  .list .item {
    display: flex;
    gap: 14px;
    align-items: center;
    padding: 12px 14px;
    border-bottom: 1px solid var(--border);
    flex-wrap: wrap;
  }
  .when {
    width: 84px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .faded {
    opacity: 0.7;
  }
  .acts {
    gap: 6px;
  }
  .grid3 {
    display: grid;
    grid-template-columns: 1.3fr 1fr 0.8fr;
    gap: 10px;
  }
  .tables {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(110px, 1fr));
    gap: 8px;
  }
  .tables .btn {
    justify-content: space-between;
  }
  .empty {
    padding: 30px;
    text-align: center;
  }
  .empty .big {
    font-size: 2em;
  }
</style>
