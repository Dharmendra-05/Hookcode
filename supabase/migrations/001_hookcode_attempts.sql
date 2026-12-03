create table if not exists public.hookcode_attempts (
    user_id uuid not null references auth.users (id) on delete cascade,
    attempt_id text not null,
    card_id text not null,
    concept_id text not null,
    difficulty text not null check (difficulty in ('starter', 'core', 'challenge')),
    format text not null check (format in ('predict', 'analogy', 'code_first', 'fill_blank', 'ai_remix')),
    correct boolean not null,
    duration_ms integer not null default 0 check (duration_ms between 0 and 600000),
    created_at timestamptz not null,
    primary key (user_id, attempt_id)
);

alter table public.hookcode_attempts enable row level security;
revoke all on table public.hookcode_attempts from anon, authenticated;
grant select, insert, update, delete on table public.hookcode_attempts to authenticated;

drop policy if exists "HookCode users read own attempts" on public.hookcode_attempts;
create policy "HookCode users read own attempts"
    on public.hookcode_attempts for select to authenticated
    using ((select auth.uid()) = user_id);

drop policy if exists "HookCode users insert own attempts" on public.hookcode_attempts;
create policy "HookCode users insert own attempts"
    on public.hookcode_attempts for insert to authenticated
    with check ((select auth.uid()) = user_id);

drop policy if exists "HookCode users update own attempts" on public.hookcode_attempts;
create policy "HookCode users update own attempts"
    on public.hookcode_attempts for update to authenticated
    using ((select auth.uid()) = user_id)
    with check ((select auth.uid()) = user_id);

drop policy if exists "HookCode users delete own attempts" on public.hookcode_attempts;
create policy "HookCode users delete own attempts"
    on public.hookcode_attempts for delete to authenticated
    using ((select auth.uid()) = user_id);
