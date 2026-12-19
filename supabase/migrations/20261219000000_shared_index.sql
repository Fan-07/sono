-- Sono's shared index: song and artist info (never audio), remembered from every lookup
-- any Sono makes, plus taste transfer codes. Only the `catalog` edge function reads and
-- writes these tables (with the service role); nothing is open to the public API.

create extension if not exists pg_trgm with schema extensions;
create extension if not exists unaccent with schema extensions;

-- folded, accent-free, lowercase text for fuzzy search
create or replace function public.sono_fold(t text) returns text
language sql immutable parallel safe
set search_path = ''
as $$
  select trim(regexp_replace(lower(extensions.unaccent('extensions.unaccent'::regdictionary, coalesce(t, ''))), '[^[:alnum:]]+', ' ', 'g'))
$$;

create table if not exists public.catalog_artists (
  id bigint primary key,              -- Deezer's artist id
  name text not null,
  fans bigint not null default 0,
  picture text,
  search_key text generated always as (public.sono_fold(name)) stored,
  updated_at timestamptz not null default now()
);

create table if not exists public.catalog_tracks (
  id bigint primary key,              -- Deezer's track id
  title text not null,
  artist text not null,               -- everyone credited, "A, B"
  artist_id bigint,
  album text,
  album_id bigint,
  cover text,
  duration int not null default 0,    -- seconds
  rank int not null default 0,        -- popularity
  isrc text,
  has_preview boolean not null default true,
  link text,
  search_key text generated always as (public.sono_fold(title || ' ' || artist)) stored,
  updated_at timestamptz not null default now()
);

create index if not exists catalog_artists_trgm on public.catalog_artists using gin (search_key extensions.gin_trgm_ops);
create index if not exists catalog_tracks_trgm on public.catalog_tracks using gin (search_key extensions.gin_trgm_ops);
create index if not exists catalog_tracks_isrc on public.catalog_tracks (isrc) where isrc is not null;
create index if not exists catalog_tracks_artist on public.catalog_tracks (artist_id, rank desc);

-- answers to recent lookups, so a popular search costs Deezer nothing for a day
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

alter table public.catalog_artists enable row level security;
alter table public.catalog_tracks enable row level security;
alter table public.lookup_cache enable row level security;
alter table public.transfers enable row level security;
-- no policies: the anon/authenticated roles can't touch these; the function uses the service role

-- fuzzy search over what's been remembered (used when Deezer can't be reached)
create or replace function public.sono_search_tracks(q text, max int default 30)
returns setof public.catalog_tracks
language sql stable
set search_path = ''
as $$
  select t.* from public.catalog_tracks t
  where t.search_key operator(extensions.%) public.sono_fold(q)
     or t.search_key like '%' || public.sono_fold(q) || '%'
  order by extensions.similarity(t.search_key, public.sono_fold(q)) * 0.7 + least(t.rank, 1000000) / 1000000.0 * 0.3 desc
  limit max
$$;

create or replace function public.sono_search_artists(q text, max int default 6)
returns setof public.catalog_artists
language sql stable
set search_path = ''
as $$
  select a.* from public.catalog_artists a
  where a.search_key operator(extensions.%) public.sono_fold(q)
  order by extensions.similarity(a.search_key, public.sono_fold(q)) * 0.6 + ln(1 + a.fans) / 17.0 * 0.4 desc
  limit max
$$;

-- housekeeping, run now and then by the function: old answers and expired codes go
create or replace function public.sono_tidy()
returns void
language sql
set search_path = ''
as $$
  delete from public.lookup_cache where created_at < now() - interval '1 day';
  delete from public.transfers where expires_at < now();
$$;

revoke all on function public.sono_search_tracks(text, int) from public, anon, authenticated;
revoke all on function public.sono_search_artists(text, int) from public, anon, authenticated;
revoke all on function public.sono_tidy() from public, anon, authenticated;
