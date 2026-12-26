; A small music player for the SPC700, and how it gets there.
;
; SoundStart sends it across and sets it going; Effect plays a sound over it.

DRIVER = $0200

; (A 8 bits, X and Y 16.)
SoundStart:
        ldx #$BBAA              ; what it says when it's ready
.ready: cpx APUIO0
        bne .ready
        ldx #DRIVER
        stx APUIO2
        lda #1
        sta APUIO1
        lda #$CC
        sta APUIO0
.begin: cmp APUIO0
        bne .begin
        ldx #0
.byte:  lda SoundData,x
        sta APUIO1
        txa
        sta APUIO0
.taken: cmp APUIO0
        bne .taken
        inx
        cpx #SoundEnd-SoundData
        bne .byte
        ldy #Player             ; and off it goes
        sty APUIO2
        stz APUIO1
        txa
        inc a
        bne .go
        inc a
.go:    sta APUIO0
.going: cmp APUIO0
        bne .going
        sta EffectCount
        rts

; Plays effect A: 1 a blip, 2 a thud, 3 a chime.
Effect: sta APUIO1
        inc EffectCount
        lda EffectCount
        sta APUIO0
        rts

SoundData:
        arch spc700
        base DRIVER

; Where the samples are: start, and where they loop.
Samples:
        dw Square,Square, Triangle,Triangle, Saw,Saw, Bell,Bell

SoundLast = $00
SoundCount = $01
SoundRow = $02
SoundOrder = $03
SoundAt = $04
SoundKeys = $06
SoundNoise = $07
TEMPO = 15

Player: mov X,#$EF
        mov SP,X
        mov Y,#0
.setup: mov A,!Settings+Y
        cmp A,#$FF
        beq .ready
        mov $F2,A
        inc Y
        mov A,!Settings+Y
        mov $F3,A
        inc Y
        bra .setup
.ready: mov $FA,#64             ; 125 times a second
        mov $F1,#$01
        mov A,#0
        mov SoundRow,A
        mov SoundOrder,A
        mov SoundNoise,A
        mov SoundCount,#1
        mov A,$F4
        mov $F4,A
        mov SoundLast,A

PlayLoop: mov A,$F4
        cmp A,SoundLast
        beq .time
        mov SoundLast,A
        call !PlayEffect
.time:  mov Y,$FD
        beq PlayLoop
        dbnz SoundCount,PlayLoop
        mov SoundCount,#TEMPO
        call !PlayRow
        bra PlayLoop

PlayRow: mov A,SoundRow
        bne .same
        mov X,SoundOrder
.look:  mov A,!Order+X
        bpl .this
        mov X,#0
        bra .look
.this:  inc X
        mov SoundOrder,X
        asl A
        mov Y,A
        mov A,!Patterns+Y
        mov SoundAt,A
        mov A,!Patterns+1+Y
        mov SoundAt+1,A
.same:  mov SoundKeys,#0
        mov X,#0
.voice: mov Y,#0
        mov A,[SoundAt]+Y
        incw SoundAt
        cmp A,#0
        beq .next
        cmp X,#4
        beq .drum
        call !PlayNote
        bra .next
.drum:  call !PlayDrum
.next:  inc X
        cmp X,#5
        bne .voice
        mov $F2,#$4C
        mov $F3,SoundKeys
        mov A,SoundRow
        inc A
        and A,#31
        mov SoundRow,A
        ret

; Note A on voice X.
PlayNote: mov Y,A
        mov A,X
        xcn A
        or A,#2
        mov $F2,A
        mov A,!PitchLow-1+Y
        mov $F3,A
        inc $F2
        mov A,!PitchHigh-1+Y
        mov $F3,A
        mov A,!VoiceBits+X
        or A,SoundKeys
        mov SoundKeys,A
        ret

; 1 a drum, 2 a snare, 3 a cymbal: on voice 4.
PlayDrum: mov Y,A
        mov $F2,#$44
        mov A,!DrumSample-1+Y
        mov $F3,A
        mov $F2,#$43
        mov A,!DrumPitch-1+Y
        mov $F3,A
        mov $F2,#$46
        mov A,!DrumFade-1+Y
        mov $F3,A
        mov A,!DrumNoise-1+Y
        mov $F2,#$3D
        mov $F3,A
        mov $F2,#$6C
        mov A,!DrumRate-1+Y
        mov $F3,A
        mov A,SoundKeys
        or A,#$10
        mov SoundKeys,A
        ret

; On voice 6, whatever the music's doing.
PlayEffect:
        mov Y,$F5
        beq .none
        mov $F2,#$64
        mov A,!EffectSample-1+Y
        mov $F3,A
        mov $F2,#$63
        mov A,!EffectPitch-1+Y
        mov $F3,A
        mov $F2,#$66
        mov A,!EffectFade-1+Y
        mov $F3,A
        mov $F2,#$4C
        mov $F3,#$40
.none:  mov A,SoundLast
        mov $F4,A
        ret

VoiceBits:   db 1,2,4,8,16,32,64,128
DrumSample: db 1,0,0
DrumPitch:  db 1,8,8
DrumFade:   db $13,$14,$19
DrumNoise:  db $00,$10,$10
DrumRate:   db $20,$3C,$3F
EffectSample: db 0,1,3
EffectPitch:  db $10,$02,$18
EffectFade:   db $15,$12,$10

; Registers and what goes in them.
Settings:
        db $6C,$20, $5D,DRIVER>>8, $0C,$60, $1C,$60, $4D,$07, $0D,$38, $6D,$60, $7D,$04, $2C,$28, $3C,$28
        db $0F,$7F, $1F,0, $2F,0, $3F,0, $4F,0, $5F,0, $6F,0, $7F,0, $2D,0, $3D,0, $5C,0
        db $00,$28, $01,$18, $04,$00, $05,$DA, $06,$8E, $07,0   ; the tune
        db $10,$10, $11,$20, $14,$02, $15,$FA, $16,$CE, $17,0   ; its harmony
        db $20,$0C, $21,$14, $24,$01, $25,$FF, $26,$90, $27,0   ; the arpeggio
        db $30,$38, $31,$38, $34,$01, $35,$FF, $36,$4C, $37,0   ; the bass
        db $40,$30, $41,$30, $42,0,   $45,$FF, $47,0            ; drums
        db $60,$40, $61,$40, $62,0,   $65,$FF, $67,0            ; effects
        db $FF

; 32 samples round, but for the bell.
Square: db $B0, $77,$77,$77,$77,$77,$77,$77,$77
        db $B3, $99,$99,$99,$99,$99,$99,$99,$99
Triangle:
        db $C0, $01,$23,$45,$67,$76,$54,$32,$10
        db $C3, $FE,$DC,$BA,$99,$99,$AB,$CD,$EF
Saw:    db $B0, $00,$11,$22,$33,$44,$55,$66,$77
        db $B3, $99,$AA,$BB,$CC,$DD,$EE,$FF,$00
Bell:   db $B3, $04,$76,$20,$DA,$9B,$E2,$57,$40

        include "song.inc"
        endbase
SoundEnd:
        arch 65816
