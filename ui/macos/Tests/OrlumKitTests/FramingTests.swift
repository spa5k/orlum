// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation
import Testing
@testable import OrlumKit

@Suite("Framing")
struct FramingTests {
    @Test func roundTrip() throws {
        let payload = Data(#"{"jsonrpc":"2.0","id":1,"method":"daemon.hello"}"#.utf8)
        let frame = try Framing.encode(payload)
        #expect(frame.count == payload.count + 4)
        #expect(Array(frame.prefix(4)) == [UInt8(payload.count), 0, 0, 0])
        var decoder = FrameDecoder()
        decoder.append(frame)
        #expect(try decoder.next() == payload)
        #expect(try decoder.next() == nil)
    }

    @Test func lengthIsLittleEndian() throws {
        let payload = Data(repeating: 0x20, count: 0x0102)
        let frame = try Framing.encode(payload)
        #expect(Array(frame.prefix(4)) == [0x02, 0x01, 0, 0])
    }

    @Test func shortReadsByteByByte() throws {
        let a = try Framing.encode(Data(#"{"a":1}"#.utf8))
        let b = try Framing.encode(Data(#"{"b":2}"#.utf8))
        var decoder = FrameDecoder()
        var frames: [Data] = []
        for byte in a + b {
            decoder.append(Data([byte]))
            while let f = try decoder.next() { frames.append(f) }
        }
        #expect(frames == [Data(#"{"a":1}"#.utf8), Data(#"{"b":2}"#.utf8)])
        #expect(decoder.bufferedCount == 0)
    }

    @Test func severalFramesInOneRead() throws {
        var decoder = FrameDecoder()
        decoder.append(try Framing.encode(Data("1".utf8)) + Framing.encode(Data("22".utf8)) + Framing.encode(Data("333".utf8)))
        #expect(try decoder.next() == Data("1".utf8))
        #expect(try decoder.next() == Data("22".utf8))
        #expect(try decoder.next() == Data("333".utf8))
        #expect(try decoder.next() == nil)
    }

    @Test func maxSizeIsAccepted() throws {
        let frame = try Framing.encode(Data(repeating: 0x20, count: Framing.maxFrame))
        var decoder = FrameDecoder()
        decoder.append(frame)
        #expect(try decoder.next()?.count == Framing.maxFrame)
    }

    @Test func oversizeIsRefusedWhenSending() {
        #expect(throws: OrlumError.self) { try Framing.encode(Data(repeating: 0, count: Framing.maxFrame + 1)) }
        do {
            _ = try Framing.encode(Data(repeating: 0, count: Framing.maxFrame + 1))
        } catch let e as OrlumError {
            #expect(e.code == .invalidParams)
            #expect(e.reason == "frame_too_large")
        } catch {
            Issue.record("unexpected \(error)")
        }
    }

    @Test func oversizeHeaderIsRejectedBeforeThePayload() {
        var decoder = FrameDecoder()
        let n = UInt32(Framing.maxFrame + 1)
        decoder.append(Data([UInt8(n & 0xff), UInt8((n >> 8) & 0xff), UInt8((n >> 16) & 0xff), UInt8(n >> 24)]))
        #expect(throws: OrlumError.self) { try decoder.next() }
    }

    @Test func emptyFramesAreRejected() {
        #expect(throws: OrlumError.self) { try Framing.encode(Data()) }
        var decoder = FrameDecoder()
        decoder.append(Data([0, 0, 0, 0]))
        #expect(throws: OrlumError.self) { try decoder.next() }
    }
}
