\version "2.24.0"

%% Piano Sonata No. 16 in C major, K. 545 (1st movement: Allegro) — W. A. Mozart.
%% Adapted from the Mutopia Project edition by Alejandro Sierra (Mutopia-2013/09/01-998),
%% licensed under Creative Commons Attribution-ShareAlike 4.0 (CC BY-SA 4.0).
%% Transpositions expanded and score cleaned for piano-practice.

\header {
  title = "Piano Sonata No. 16 in C major, K. 545 (1st mvt)"
  composer = "Wolfgang Amadeus Mozart"
  copyright = "CC BY-SA 4.0"
}

upper = { \clef "treble"
  \key c \major
  \time 4/4
  \repeat volta 2 { { \absolute {
        c''2-1(\mp e''4-3 g''4-5 b'4.-1_> c''16 d''16 c''4) r4 a''2-3(_> g''4\< c'''4\! g''4-3_> f''8\trill\> e''16 f''16 e''4)\! r4 a'8\p\< b'16 c''16 d''16-1 e''16 f''16 g''16\! a''16\> g''16 f''16 e''16 d''16 c''16-4 b'16 a'16\! g'8\< a'16 b'16 c''16-1 d''16 e''16 f''16\! g''16\> f''16 e''16 d''16 c''16  b'16-4 a'16 g'16\! f'8\< g'16 a'16 b'16-1 c''16 d''16 e''16\! f''16\> e''16 d''16 c''16  { b'16 a'16-4 g'16 f'16\! } e'8\< f'16 g'16 a'16-1 b'16 c''16 d''16\! e''16\> d''16 c''16 b'16 a'16  g'16-4 f'16 e'16\!
      } \absolute {
        d'8\p e'16 f'16 g'16-1 a'16 b'16 cis''16 d''16 a'16\< b'16 cis''16 d''16-1 e''16 f''16 g''16\! a''16 b''16 c'''!16 b''16 a''16 g''16 f''16-3 e''16 f''16 g''16 a''16 g''16 f''16 e''16 d''16 c''!16-2
      } \absolute {
        b'8->\f( g''8) e''8-.-3 c''8-.-1 d''8-2( g''8) e''8-. c''8-. d''4-. < b' d'' g'' >4-. g'4-.-2 r4
      } } { \absolute {
        r1 d'''8\mp( b''8) g''4.( a''16 b''16 a''8 g''8) \acciaccatura a''8 g''8.\trill-3( fis''16-.-2) fis''4-3 r2 d'''8\mp( b''8) g''4.( a''16 b''16 a''8 g''8) \acciaccatura a''8 g''8.\trill-3( fis''16) fis''4 r2
      } \absolute {
        d'''4->-5 r16 d'''16-5 b''16-4 g''16-2 e''4-1 r16 e''16(-1 g''16-2 e''16) c'''4-> r16 c'''16( a''16 fis''16 d''4)
      } \absolute {
        r16 d''16( fis''16 d''16) b''4->-5 r16 b''16( g''16 e''16 c''4) r16 c''16( e''16 c''16 a''4->-5) r16 a''16-5( fis''16-4 d''16-2 b'4) r16 g''16-5( d''16-3 b'16-2
      } \absolute {
        a'2\p) \acciaccatura b'8-2 c''4-.-3\< \acciaccatura dis''8-2 e''4-.-3\! \acciaccatura { gis''8-2 } a''4.-> b''32( a''32 gis''32 a''32 c'''8-5 a''8-3) c'''8( a''8) b''8-3(\f g''8-1) d'''2-5(\sf c'''16 b''16 a''16 g''16) 
        \acciaccatura b''8-3 a''1\trill g''4 g''16-2( d''16 g''16 b''16-4 d'''16-5 b''16-4 g''16 b''16-4 c'''16-5 a''16-3 fis''16-2 a''16-4 g''4-.) g'16-2( d'16 g'16 b'16-4 d''16_> b'16-4 g'16 b'16-4 c''16-> a'16-3 fis'16-2 a'16-4 g'4-.) < d'' b'' >4-. < b' g''-4 >4-. r4
      } } }  \repeat volta 2 { \absolute {
      g'4-. g''16-2( d''16 g''16 bes''16-3 d'''16-5 bes''16-3 g''16 bes''16 c'''16-5 a''16-3 fis''16-2 a''16-4 g''4-.) g'16-2_( d'16 g'16 bes'16-3 d''16 bes'16-3 g'16 bes'16 c''16-5 a'16-3 fis'16-2 a'16-4 g'4-.) r4 r16 g''16-2 bes''16-4 a''16 g''16 f''16 e''16-4 d''16 cis''4-.\sf r4 r16 cis'''16-3( e'''16 d'''16 cis'''16 bes''16 a''16 g''16-3 f''4\sf) d''16-2( a'16-1 d''16 f''16-4 a''16 f''16-4 d''16-2 f''16 g''16-5 e''16-3 cis''16-2 e''16-4 d''4-.) d'16-2 a16 d'16 f'16-4 a'16 f'16 d'16-2 f'16 g'16-5 e'16-3 cis'16 e'16 r16 d'16-1( e'16 f'16 g'16-1 a'16 b'16 cis''16 d''4-.\sf) r4 r16 b'16-1( c''16 d''16 e''16-1 fis''16 gis''16 a''16 b''4-.\sf) r4 r16 a''16-1( e'''16-5 d'''16 c'''16 b''16 a''16 g''16 f''4-.\sf) r4 r16 g''16-1( d'''16-5 c'''16 b''16 a''16 g''16 f''16-3 e''4-.\sf) r4 r16 f''16-1( c'''16-5 b''16 a''16 g''16 f''16 e''16-3 d''4-.\sf) r4 r16 e''16-1( b''16-5 a''16 gis''16 f''16 e''16 d''16-3 c''4-.\sf) r4 \break r16 bes'16-3 d''16 c''16 bes'16 a'16 g'16 f'16-3 e'16\> f'16-1 g'16 a'16 bes'16 c''16-1 d''16 e''16\!
    } { \absolute {
        f''2-1(\mp a''4-3 c'''4-5 e''4.-1_> f''16 g''16 f''4) r4 d'''2-3(_> c'''4\< f'''4\! c'''4-3_> bes''8\trill\> a''16 bes''16 a''4)\! r4 d''8\p\< e''16 f''16 g''16-1 a''16 bes''16 c'''16\! d'''16\> c'''16 bes''16 a''16 g''16 f''16-4 e''16 d''16\! c''8\< d''16 e''16 f''16-1 g''16 a''16 bes''16\! c'''16\> bes''16 a''16 g''16 f''16  e''16-3 d''16 c''16\! bes'8\< c''16 d''16 e''16-1 f''16 g''16 a''16\! bes''16\> a''16 g''16 f''16  { e''16-3 d''16 c''16 bes'16-2\! } a'8\< bes'16 c''16 d''16-1 e''16 f''16 g''16\! a''16\> g''16 f''16 e''16 d''16  c''16-3 bes'16 a'16\!
      } } \absolute {
      a''4-. r4 r4 < c'' a''-5 >4-. < c'' g''-4 >4-. r4 r4 < c'' g''-5 >4-. < c'' f''-4 >4-. r4 r4 < b' f''-5 >4-. < c''-2 e''-4 >4-. r4 r4 < c'' e'' >4-. d''16-5 d'16 e'16 f'16 g'16 a'16 b'16 cis''16 d''16 a'16-1 b'16 cis''16 d''16-1 e''16 f''16 g''16-1 a''16 b''16 c'''16 b''16 a''16 g''16 f''16 e''16 f''16 g''16 a''16 g''16 f''16 e''16 d''16 c''16-2 \absolute {
        b'8->\f( g''8) e''8-.-3 c''8-.-1 d''8-2( g''8) e''8-. c''8-. d''4-. < b' d'' g'' >4-. g'4-.-2 r4
      }
    } { \absolute {
        r1 g''8\mp( e''8) c''4.( d''16 e''16 d''8 c''8) \acciaccatura d''8 c''8.\trill-3( b'16-.-2) b'4-3 r2 g''8\mp( e''8) c''4.( d''16 e''16 d''8 c''8) \acciaccatura d''8 c''8.\trill-3( b'16) b'4 r2
      } } { { \absolute {
          g''4->-5 r16 g''16-5 e''16-4 c''16-2 a'4-1 r16 a'16(-1 c''16-2 a'16) f''4-> r16 f''16( d''16 b'16 g'4)
        } } { \absolute {
          r16 g''16( b''16 g''16) e'''4->-5 r16 e'''16( c'''16 a''16 f''4) r16 f''16( a''16 f''16 d'''4->-5) r16 d'''16-5( b''16-4 g''16-2 e''4) r16 c'''16-5( g''16-3 e''16-2
        } \absolute { d''2\p) \acciaccatura cis''8-2 d''4-. \acciaccatura cis''8 d''4-. } } \absolute {
        a''2\p \acciaccatura gis''8-2 a''4-. \acciaccatura gis''8 a''4-. g''8-1\f( a''16 b''16 c'''16-1 d'''16 e'''16 d'''16 c'''16 b''16-4 a''16 g''16 f''16 e''16-3 d''16 c''16) 
        \acciaccatura e''8-3 d''1\trill 
        c''4-. c''16-2 g'16_> c''16 e''16-4 g''16 e''16-4 c''16 e''16-4 f''16_> d''16-3 b'16 d''16-3 c''4-. c'16-2 g16-> c'16 e'16-4 g'16 e'16-4 c'16 e'16-4 f'16-> d'16-3 b16 d'16-3 c'4-. < e''-1 g''-2 c'''-5 >4-. c''4-2 r4
      } } }  }

lower = { \clef "treble"
  \key c \major
  \time 4/4
  \repeat volta 2 { { \absolute {
        c'8-5(\p g'8-1 e'8-3 g'8 c'8 g'8 e'8 g'8) d'8-4 g'8-1 f'8-2 g'8 c'8-5 g'8-1 e'8-3 g'8 c'8 a'8-1 f'8-2 a'8 c'8 g'8-1 e'8-3 g'8 b8-5 g'8-1 d'8-3 g'8 c'8-4 g'8-1 e'8-2 g'8 f'4 r4 r4 \clef "bass"
        < f c' >4_4-. < e c' >4-. r4 r4 < e c' >4_4-. < d c' >4-. r4 r4 < d b >4_4-.
      } \absolute {
        < c c' >4-. r4 r4 < c-5 e-3 >4-. < f-2 a-1 >1 f4._3( g8 a4. fis8_2)
      } \absolute {
        g,16-5 b,16-4 d16-2 g16 g,16-5 c16-3 e16-2 g16 g,16 b,16 d16 g16 g,16 c16 e16 g16 g,4-. g4-. g,4-. r4
      } } { \absolute {
        cis'16->\p-2( d'16 cis'16 d'16 cis'16 d'16 cis'16 d'16 c'16_2-> d'16 c'16 d'16 c'16 d'16 c'16 d'16) b16->_3 d'16 b16 d'16 \repeat unfold 3 { b16 d'16 b16 d'16 }  c'16-2\mp d'16 b16-3 d'16 a16-4 d'16 b16-3 d'16 c'16 d'16 b16 d'16 c'16 d'16 a16 d'16 \repeat unfold 4 { b16 d'16 b16 d'16 }  c'16 d'16 b16 d'16 a16 d'16 b16 d'16 c'16 d'16 b16 d'16 c'16 d'16 a16 d'16
      } \absolute {
        \clef "treble"
        r16 b16-5( d'16-4 g'16-2 b'4) r16 c'16-5( e'16-4 g'16-2 c''4) r16 a16-5( c'16-4 fis'16-2 a'4) r16 b16-5( d'16-4 fis'16-2 b'4)
      } \absolute {
        r16 g16-5( b16-4 e'16-2 g'4) r16 a16-5( c'16-4 e'16-2 a'4) r16 fis16-5( a16-4 d'16-2 fis'4) r16 g16-5( b16-4 d'16-2 g'4)
      } \absolute {
        \clef "treble"
        \repeat unfold 16 < c' e' >8-.  d'16_5 b'16_1 g'16_2 b'16 \repeat unfold 3 { d'16 b'16 g'16 b'16 }  \repeat unfold 4 { d'16 c''16 fis'16 c''16 }  < g'-2 b'-1 >4 r4 r4 < a' c'' d' >4 < g'-2 b'-1 >4 r4 r4 \clef "bass"
        < d a c' >4 < g b >4 < g g, >4 < g g, >4 r4
      } } }  \repeat volta 2 {
    \absolute {
      < g, g >4 r4 r4 \clef "treble"
      < d' a' c'' >4( < g'-3 bes'-1 >4) r4 r4 \clef "bass"
      < d a c' >4 \absolute {
        r16 g16_5( a16 bes16 c'16 d'16 e'16-3 fis'16 g'4-.\sf) r4
      } \absolute {
        r16 a16_5( b16 c'16 d'16 e'16 fis'16-3 gis'16 a'4-.\sf) r4
      } < d, d >4 r4 r4 \clef "treble"
      < a e' g' >4( < d'-3 f'-1 >4-.) r4 r4 \clef "bass"
      < a, e g >4( < d_5 f_4 >4-.) r4 r16 d'16-3( f'16 e'16 d'16 c'16-1 b16 a16 gis4-.)\sf r4 r16 gis16-3( b16 a16 gis16 f!16-1 e16 d16 c4-.)\sf r4 \clef "treble"
      r16 d'16-5( a'16-1 g'16 f'16 e'16-1 d'16 c'16 \break b4-.\sf) r4 r16 c'16-5( g'16 f'16 e'16 d'16-1 c'16 b16 a4-.\sf) r4 r16 b16-5( f'16 e'16 d'16 c'16-1 b16 a16 \clef "bass"
      gis4-.\sf) r4 r16 a16-3( c'16-1 b16 a16 g16-1 f16 e16 d2\sf) < c g bes >2\sf
    } \clef "treble"
    { \absolute {
        f'8-5(\p c''8-1 a'8-3 c''8 f'8 c''8 a'8 c''8) g'8-4 c''8-1 bes'8-2 c''8 f'8-5 c''8-1 a'8-3 c''8 f'8 d''8-1 bes'8-2 d''8 f'8 c''8-1 a'8-3 c''8 e'8-5 c''8-1 g'8-3 c''8 f'8-4 c''8-1 a'8-2 c''8 bes'4 r4 r4 \clef "bass"
        < bes f' >4_4-. < a f' >4-. r4 r4 < a f' >4_4-. < g f' >4-. r4 r4 < g e' >4_4-.
      } } \absolute {
      < f f' >4-. r4 r2 f8-5 g16 a16 bes16 c'16 d'16-3 e'16 f'16 e'16 d'16-1 c'16 bes16 a16-1 g16 f16 e8 f16 g16 a16 b16-4 c'16 d'16 e'16 d'16 c'16 b16 a16-1 g16 f16 e16 d8 e16 f16 g16 a16 b16-3 c'16 d'16 c'16 b16 a16 g16-1 f16 e16 d16 { \absolute {
          c8-5 d16 e16 f16 g16 a16-3 b16 c'16 b16 a16-1 g16 f16 e16-1 d16 c16
        } } \once \set fingeringOrientations = #'(right)
      < f-2 a-1 >1\p f4.-3 g8 a4. fis8-2 \absolute {
        g,16-5 b,16-4 d16-2 g16 g,16-5 c16-3 e16-2 g16 g,16 b,16 d16 g16 g,16 c16 e16 g16 g,4-. g4-. g,4-. r4
      }
    } \clef "treble"
    { \absolute {
        fis'16->\p-2( g'16 fis'16 g'16 fis'16 g'16 fis'16 g'16 f'16_2-> g'16 f'16 g'16 f'16 g'16 f'16 g'16) e'16->_3 g'16 e'16 g'16 \repeat unfold 3 { e'16 g'16 e'16 g'16 }  f'16-2\mp g'16 e'16-3 g'16 d'16-4 g'16 e'16-3 g'16 f'16 g'16 e'16 g'16 f'16 g'16 d'16 g'16 \repeat unfold 4 { e'16 g'16 e'16 g'16 }  f'16 g'16 e'16 g'16 d'16 g'16 e'16 g'16 f'16 g'16 e'16 g'16 f'16 g'16 d'16 g'16
      } } { { \absolute {
          \clef "treble"
          r16 e16-5( g16-4 c'16-2 e'4) r16 f16-5( a16-4 c'16-2 f'4) r16 d16-5( f16-4 b16-2 d'4) r16 e16-5( g16-4 b16-2 e'4)
        } } { \absolute {
          r16 c'16-5( e'16-4 a'16-2 c''4) r16 d'16-5( f'16-4 a'16-2 d''4) r16 b16-5( d'16-4 g'16-2 b'4) r16 c'16-5( e'16-4 g'16-2 c''4)
        } } \absolute {
        r8 \repeat unfold 7 { < f' a' >8-. }  \clef "bass"
        r8 \repeat unfold 7 { < fis c' ees' >8-. }  \repeat unfold 4 { g16-5 e'16 c'16-2 e'16 }  \repeat unfold 4 { g16 f'16 b16 f'16 }  < c'-2 e'-1 >4-. r4 r4 < g d' f' >4( 
        < c'_3 e'_1 >4-.) r4 r4 < g, d f >4( < c e >4) < c c' >4-. < c c, >4 r4
      } }
  }  }

\score {
  \new PianoStaff <<
    \new Staff = "upper" \upper
    \new Staff = "lower" \lower
  >>
  \layout { }
}

\score {
  \unfoldRepeats
  \new PianoStaff <<
    \new Staff = "upper" \upper
    \new Staff = "lower" \lower
  >>
  \midi { \tempo 4 = 126 }
}
