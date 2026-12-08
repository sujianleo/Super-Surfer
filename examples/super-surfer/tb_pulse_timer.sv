// SPDX-License-Identifier: EUPL-1.2
`timescale 1ns/1ps

module tb_pulse_timer;
    logic clk = 1'b0;
    logic rst_n = 1'b0;
    logic start = 1'b0;
    logic [3:0] delay_cycles = '0;
    wire busy, done, timeout_seen;

    pulse_timer dut (.*);
    always #5 clk = ~clk;

    task automatic run_timer(input logic [3:0] cycles);
        @(negedge clk);
        start = 1'b1;
        delay_cycles = cycles;
        @(negedge clk);
        start = 1'b0;
        wait (done);
        if (busy || !timeout_seen)
            $fatal(1, "Timer outputs disagree at expiration");
        @(negedge clk);
        if (!done)
            $fatal(1, "Completion pulse ended before the next cycle");
        @(negedge clk);
        if (done)
            $fatal(1, "Completion pulse lasted longer than one cycle");
    endtask

    initial begin
        $dumpfile("pulse_timer.fst");
        $dumpvars(0, tb_pulse_timer);
        repeat (2) @(negedge clk);
        rst_n = 1'b1;
        run_timer(4'd4);
        run_timer(4'd6);
        repeat (2) @(negedge clk);
        $finish;
    end

    initial begin
        #250;
        $fatal(1, "Timer did not complete");
    end
endmodule
