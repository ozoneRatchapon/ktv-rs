// Payer names for the band backdrop's thank-yous, paired with bank tips in the room's Durable Object (worker/room.js),
// so every screen shows the same thing. Pure: no Workers APIs; the state is one small object the room stores.
//
// A payer types their name and an amount on public/tipnote.html. Two orders work:
// - name first: the room hands back the amount to pay. It is the amount they typed when nobody else is waiting on
//   it; when someone is, a few satang are added (฿100.37) so the two payments cannot be mixed up. Their page shows
//   a PromptPay QR with that amount filled in, and waits until the tip arrives and their name is on the screen.
// - paid first: the tip was thanked without a name; a name for the same amount within PAIR_MS names it then.
// A name alone never shows: only a payment puts text on the screen.
//
// Every tip also goes into the band's summary (worker/room.js keeps one entry per tip under `log:<email id>`, LOG_MS
// long), named when its payer's name comes: `log` here is that entry's storage key.

/** Names and unnamed tips meet within this long. */
export const PAIR_MS = 15 * 60 * 1000;
/** Names waiting for their payment in one room. */
export const MAX_CLAIMS = 200;
/** Names kept for the "thank you" strip on the screens. */
export const MAX_WALL = 8;

/** The band's after-show summary keeps each tip this long. */
export const LOG_MS = 3 * 24 * 60 * 60 * 1000;
export const LOG_PREFIX = 'log:';

/** Summary entries (`{at, amount, from, name, message}`) newest first, those still within LOG_MS, and their total in
 *  satang (`cents` turns an amount into satang). */
export function tip_summary(entries, now, cents) {
    const tips = entries.filter((e) => now - e.at <= LOG_MS).sort((a, b) => b.at - a.at);
    return { tips, total: tips.reduce((sum, e) => sum + cents(e.amount), 0) };
}

export const new_tip_state = () => ({ claims: [], unnamed: [], wall: [] });

const forget_old = (state, now) => {
    state.claims = state.claims.filter((c) => now - c.at <= PAIR_MS);
    state.unnamed = state.unnamed.filter((t) => now - t.at <= PAIR_MS);
};

/** Satang to pay for `want`: `want` itself when no waiting name holds it, else `want` plus 1–99 satang that none
 *  holds (`random` gives 0 ≤ x < 1), or null when all are taken. */
export function allocate_cents(want, held, random = Math.random) {
    if (!held.has(want)) return want;
    const start = Math.floor(random() * 99);
    for (let i = 0; i < 99; i += 1) {
        const cents = want + 1 + ((start + i) % 99);
        if (!held.has(cents)) return cents;
    }
    return null;
}

const remember = (state, name) => {
    state.wall = [name, ...state.wall.filter((n) => n !== name)].slice(0, MAX_WALL);
};

/** A bank tip (`cents`, `amount` as the bank wrote it, `from` its bank code): the thank-you to show, named by the
 *  waiting name with exactly that amount. */
export function on_tip(state, tip, now) {
    forget_old(state, now);
    const claim = state.claims.find((c) => c.state === 'waiting' && c.cents === tip.cents);
    if (claim) {
        claim.state = 'shown';
        remember(state, claim.name);
        return { amount: tip.amount, from: tip.from, name: claim.name, message: claim.message };
    }
    state.unnamed.push({ amount: tip.amount, from: tip.from, cents: tip.cents, at: now, log: tip.log ?? '' });
    return { amount: tip.amount, from: tip.from, name: '', message: '' };
}

/** A payer's name (`want` satang typed): `{claim, show}`. `claim.cents` is what to pay; `show` is a named thank-you
 *  when a tip of that amount already came in without a name (`claim.state` 'shown'), else null (it waits), or
 *  `{claim: null}` when the room is full. */
export function on_claim(state, { id, name, message, want, replaces = '' }, now, random) {
    forget_old(state, now);
    // The payer went back and changed their name or amount: the earlier one (still waiting) no longer holds its amount
    if (replaces) state.claims = state.claims.filter((c) => !(c.id === replaces && c.state === 'waiting'));
    const i = state.unnamed.findIndex((t) => t.cents === want);
    if (i >= 0) {
        const [tip] = state.unnamed.splice(i, 1);
        const claim = { id, name, message, cents: want, at: now, state: 'shown' };
        state.claims.push(claim);
        remember(state, name);
        return { claim, show: { amount: tip.amount, from: tip.from, name, message }, log: tip.log ?? '' };
    }
    const waiting = state.claims.filter((c) => c.state === 'waiting');
    if (waiting.length >= MAX_CLAIMS) return { claim: null, show: null };
    const cents = allocate_cents(want, new Set(waiting.map((c) => c.cents)), random);
    if (cents === null) return { claim: null, show: null };
    const claim = { id, name, message, cents, at: now, state: 'waiting' };
    state.claims.push(claim);
    return { claim, show: null };
}

/** `{state: 'waiting' | 'shown' | 'expired', cents}` for the payer's page. */
export function claim_status(state, id, now) {
    const claim = state.claims.find((c) => c.id === id);
    if (!claim) return { state: 'expired', cents: 0 };
    if (claim.state === 'waiting' && now - claim.at > PAIR_MS) return { state: 'expired', cents: claim.cents };
    return { state: claim.state, cents: claim.cents };
}
