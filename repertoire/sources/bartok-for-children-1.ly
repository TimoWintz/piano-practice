\version "2.24.0"

%% Béla Bartók, For Children (Gyermekeknek), Book 1 no. I, on the
%% folk song "Süssünk, süssünk valamit".
%% Transcribed for piano-practice from the first edition: Rozsnyai Károly,
%% Budapest, 1909 (plates R.K. 376-378), which is in the public domain. The
%% later revised edition (1945) is not used. This transcription is dedicated
%% to the public domain under CC0 1.0
%% (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "Süssünk, süssünk valamit"
  subtitle = "For Children, book 1 no. 1"
  composer = "Béla Bartók"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key c \major
  \time 2/4
  \tempo "Allegro"
  g''8-4-.\p_\markup { \italic semplice } g''-4( a''-5-.) a''-5( | g''-4-.) g''-4( e''4--) |
  f''8-3-. f''-3( d''-1-.) d''-1( | e''-3-.) e''-3( c''4--) |
  g''8-. g''( a''-.) a''( | g''-.) g''( e''4--) |
  f''8-. f''( d''-.) d''( | e''-.) e''( c''4--) |
  c''8-1\<( e''-3 c'' e'' | g''4-5--)\! g''-5-- |
  c''8\<( e'' c'' e'' | g''4-5--)\! g''-2-- |
  c'''8-5-.\> c'''-5( a''-3-.) a''-3-. | f''4( a'') |
  g''8-2-. g''-5( f'' e'') | d''4( c'')\! |
  c''8(_\markup { \italic "più p" } e'' c'' e'' | g''4--) g''-- |
  c''8( e'' c'' e'' | g''4--) g''-- |
  c'''8-. c'''( a''-.) a''-. | f''4( a'') |
  g''8-.^\markup { \italic rit. } g''( f'' e'') | d''4( c'') |
  \bar "|."
}

lower = {
  \clef treble
  \key c \major
  \time 2/4
  e'8-3(_\markup { \italic "sempre legato" } g'-1 f' g' | e' g' c' g' |
  d' g' f' g' | c' g' d' g' |
  e' g' f' g' | e' g' c' g' |
  d' g' f' g' | c' g' d' g') |
  e'8( g') r4 | d''8-1( c''-2) c''-1( b'-2) |
  b'8( a') r4 | a'8( g') g'( f') |
  f'8( e') r4 | r8 d'-4( e' f') |
  r4 g'4->( | g'8 f' e' c') |
  R2 | d''8( c'') c''( b') |
  b'8( a') r4 | a'8( g') g'( f') |
  f'8( e') r4 | r8 d'( e' f') |
  r4 g'4( | g'8 f' e' c') |
  \bar "|."
}

\score {
  \new PianoStaff <<
    \new Staff = "upper" \upper
    \new Staff = "lower" \lower
  >>
  \layout { }
  \midi { \tempo 4 = 90 }
}
