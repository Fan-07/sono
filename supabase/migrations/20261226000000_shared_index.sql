-- Sono's shared index: who's who in music (never audio), plus taste transfer codes.
--
-- Names, albums, lengths and listen counts come from MusicBrainz and ListenBrainz, whose
-- data is free to copy (CC0). The `catalog` edge function fills these tables by itself, the
-- most listened-to artists first (see /crawl there), and is the only thing that can read
-- or write them: nothing is open to the public API.

create extension if not exists pg_trgm with schema extensions;
create extension if not exists unaccent with schema extensions;
create extension if not exists pg_net;
create extension if not exists pg_cron;

-- folded, accent-free, lowercase text for fuzzy search
create or replace function public.sono_fold(t text) returns text
language sql immutable parallel safe
set search_path = ''
as $$
  select trim(regexp_replace(lower(extensions.unaccent('extensions.unaccent'::regdictionary, coalesce(t, ''))), '[^[:alnum:]]+', ' ', 'g'))
$$;

create table if not exists public.catalog_artists (
  mbid uuid primary key,
  name text not null,
  -- the name on most of their songs when it isn't `name` (Ye's say Kanye West)
  aka text,
  listens bigint not null default 0,
  name_key text generated always as (public.sono_fold(name)) stored,
  aka_key text generated always as (public.sono_fold(coalesce(aka, name))) stored,
  claimed_at timestamptz,             -- being fetched since
  crawled_at timestamptz              -- their songs were last fetched
);

create table if not exists public.catalog_tracks (
  mbid uuid primary key,
  title text not null,
  artist text not null,               -- everyone credited, as written
  artist_mbid uuid not null references public.catalog_artists (mbid) on delete cascade,
  album text,
  release_mbid uuid,                  -- whose cover it wears (Cover Art Archive)
  duration int not null default 0,    -- seconds
  listens bigint not null default 0,
  search_key text generated always as (public.sono_fold(title || ' ' || artist)) stored
);

create index if not exists catalog_artists_name_trgm on public.catalog_artists using gin (name_key extensions.gin_trgm_ops);
create index if not exists catalog_artists_aka_trgm on public.catalog_artists using gin (aka_key extensions.gin_trgm_ops);
create index if not exists catalog_artists_todo on public.catalog_artists (listens desc) where crawled_at is null;
create index if not exists catalog_artists_age on public.catalog_artists (crawled_at) where crawled_at is not null;
create index if not exists catalog_tracks_trgm on public.catalog_tracks using gin (search_key extensions.gin_trgm_ops);
create index if not exists catalog_tracks_artist on public.catalog_tracks (artist_mbid, listens desc);

-- answers to recent lookups, kept for a day so a popular search is quick
create table if not exists public.lookup_cache (
  key text primary key,
  payload jsonb not null,
  created_at timestamptz not null default now()
);
create index if not exists lookup_cache_age on public.lookup_cache (created_at);

-- taste transfer codes: a week each
create table if not exists public.transfers (
  code text primary key,
  payload jsonb not null,
  created_at timestamptz not null default now(),
  expires_at timestamptz not null default now() + interval '7 days'
);
create index if not exists transfers_expiry on public.transfers (expires_at);

-- the password between the timer below and the function's /crawl
create table if not exists public.crawl_settings (
  only_row boolean primary key default true check (only_row),
  key text not null default encode(extensions.gen_random_bytes(24), 'hex'),
  url text,                           -- https://<project>.supabase.co/functions/v1/catalog/crawl
  want_artists int not null default 50000,
  max_bytes bigint not null default 350 * 1024 * 1024
);
insert into public.crawl_settings default values on conflict do nothing;

alter table public.catalog_artists enable row level security;
alter table public.catalog_tracks enable row level security;
alter table public.lookup_cache enable row level security;
alter table public.transfers enable row level security;
alter table public.crawl_settings enable row level security;
-- no policies: the anon/authenticated roles can't touch these; the function uses the service role
revoke all on public.catalog_artists, public.catalog_tracks, public.lookup_cache, public.transfers, public.crawl_settings from anon, authenticated;

-- songs matching a search, typos allowed, the most listened-to first among equals
create or replace function public.sono_search_tracks(q text, max int default 30)
returns setof public.catalog_tracks
language sql stable
set search_path = ''
as $$
  with f as (select public.sono_fold(q) as k)
  select t.* from public.catalog_tracks t, f
  where f.k <> '' and (t.search_key operator(extensions.%) f.k or t.search_key like '%' || f.k || '%')
  order by extensions.similarity(t.search_key, f.k) * 0.6 + ln(1 + t.listens) / 15.0 * 0.4 desc
  limit max
$$;

-- artists whose name (or the name on their songs) is what was typed, or close to it
create or replace function public.sono_search_artists(q text, max int default 6)
returns setof public.catalog_artists
language sql stable
set search_path = ''
as $$
  with f as (select public.sono_fold(q) as k)
  select a.* from public.catalog_artists a, f
  where f.k <> '' and (a.name_key operator(extensions.%) f.k or a.aka_key operator(extensions.%) f.k
    or a.name_key like f.k || '%' or a.aka_key like f.k || '%')
  order by greatest(extensions.similarity(a.name_key, f.k), extensions.similarity(a.aka_key, f.k)) * 0.6
    + ln(1 + a.listens) / 19.0 * 0.4 desc
  limit max
$$;

-- the next artists to fetch songs for: new ones by how much they're listened to, then,
-- once there are enough, the ones fetched longest ago (over a month)
create or replace function public.sono_claim(n int)
returns setof public.catalog_artists
language plpgsql
set search_path = ''
as $$
declare
  s public.crawl_settings;
  have bigint;
begin
  select * into s from public.crawl_settings;
  select count(*) into have from public.catalog_artists where crawled_at is not null;
  if have < s.want_artists and pg_catalog.pg_database_size(pg_catalog.current_database()) < s.max_bytes then
    return query
      update public.catalog_artists a set claimed_at = now()
      where a.mbid in (
        select c.mbid from public.catalog_artists c
        where c.crawled_at is null and (c.claimed_at is null or c.claimed_at < now() - interval '10 minutes')
        order by c.listens desc limit n for update skip locked)
      returning a.*;
  else
    return query
      update public.catalog_artists a set claimed_at = now()
      where a.mbid in (
        select c.mbid from public.catalog_artists c
        where c.crawled_at < now() - interval '30 days' and c.claimed_at < now() - interval '10 minutes'
        order by c.crawled_at limit n for update skip locked)
      returning a.*;
  end if;
end
$$;

-- housekeeping: old answers and expired codes go
create or replace function public.sono_tidy()
returns void
language sql
set search_path = ''
as $$
  delete from public.lookup_cache where created_at < now() - interval '1 day';
  delete from public.transfers where expires_at < now();
$$;

create or replace function public.sono_crawl_tick()
returns void
language plpgsql
set search_path = ''
as $$
declare
  s public.crawl_settings;
begin
  select * into s from public.crawl_settings;
  if s.url is not null then
    perform net.http_post(url := s.url, headers := jsonb_build_object('x-sono-key', s.key, 'Content-Type', 'application/json'),
      body := '{}'::jsonb, timeout_milliseconds := 5000);
  end if;
end
$$;

revoke all on function public.sono_search_tracks(text, int) from public, anon, authenticated;
revoke all on function public.sono_search_artists(text, int) from public, anon, authenticated;
revoke all on function public.sono_claim(int) from public, anon, authenticated;
revoke all on function public.sono_tidy() from public, anon, authenticated;
revoke all on function public.sono_crawl_tick() from public, anon, authenticated;
grant execute on function public.sono_search_tracks(text, int), public.sono_search_artists(text, int), public.sono_claim(int), public.sono_tidy() to service_role;

select cron.schedule('sono-crawl', '* * * * *', 'select public.sono_crawl_tick()');
select cron.schedule('sono-tidy', '17 3 * * *', 'select public.sono_tidy()');
