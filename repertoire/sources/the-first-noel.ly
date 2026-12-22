\version "2.24.0"

%% Flowing 3/4 broken-chord accompaniment in D major with full verse and harmonized chorus.
%% An arrangement for piano-practice, level 3. The melody is in the
%% public domain; this arrangement is dedicated to the public domain under
%% CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "The First Noel"
  composer = "Traditional (English)"
  arranger = "piano-practice"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key d \major
  \time 3/4
  \partial 4
  fis'8-3 e'-2 |
  d'4.-1 e'8-2 fis'-3 g'-4 | a'2-5 b'8-3 cis''-4 | d''4-5 cis''-4 b'-3 | a'2-2 b'8-3 cis''-4 |
  d''4-5 cis''-4 b'-3 | a'4-1 b'-2 cis''-3 | d''4-4 a'-2 g'-1 | fis'2-2 fis'8-3 e'-2 |
  d'4.-1 e'8-2 fis'-3 g'-4 | a'2-5 b'8-3 cis''-4 | <fis' d''>4-5 <e' cis''>-4 <d' b'>-3 | <d' a'>2-2 b'8-3 cis''-4 |
  <fis' d''>4-5 <e' cis''>-4 <d' b'>-3 | <d' a'>4-1 <g' b'>-3 <g' cis''>-4 | <fis' d''>4-5 <d' a'>-2 <cis' g'>-1 | <a d' fis'>2-3 fis'8-3 e'-2 |
  % Chorus: Noel, Noel
  d'4.-1 e'8-2 fis'-3 g'-4 | <d' a'>2-3 <fis' d''>8-5 <e' cis''>-4 | <d' b'>2-3 <d' b'>4 | <cis' a'>2.-2 |
  <fis' d''>4-5 <e' cis''>-4 <d' b'>-3 | <d' a'>4-1 <g' b'>-3 <g' cis''>-4 | <fis' d''>4-5 <d' a'>-2 <cis' g'>-1 | <a d' fis'>2.-3 |
  \bar "|."
}

lower = {
  \clef bass
  \key d \major
  \time 3/4
  \partial 4
  r4 |
  d,8-5 a, d fis a4 | a,8-5 e a cis' a4 | b,8-4 fis b d' b4 | fis,8-5 cis fis a fis4 |
  g,8-5 d g b g4 | d,8-5 a, d fis a4 | g,8-5 d g b a, e | d,8-5 a, d fis a4 |
  d,8-5 a, d fis a4 | a,8-5 e a cis' a4 | b,4-4 <fis b> <fis b> | fis,4-5 <cis fis a> <cis fis a> |
  g,4-5 <g b> <g b> | d,4-5 <fis a> <e g a> | g,4-5 <g b> <a, e g> | d,4-5 <fis a> <fis a> |
  d,8-5 a, d fis a4 | fis,8-5 cis fis a fis4 | g,8-5 d g b g4 | a,8-5 e a g e4 |
  b,4-4 <fis b> <g b> | d,4-5 <fis a> <e g a> | g,4-5 <g b> <a, e g> | <d, a, d>2. |
  \bar "|."
}

\score {
  \new PianoStaff <<
    \new Staff = "upper" \upper
    \new Staff = "lower" \lower
  >>
  \layout { }
  \midi { \tempo 4 = 96 }
}
