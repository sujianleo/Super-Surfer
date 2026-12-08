// SPDX-License-Identifier: EUPL-1.2
module pulse_timer (
    input  logic       clk,
    input  logic       rst_n,
    input  logic       start,
    input  logic [3:0] delay_cycles,
    output wire        busy,
    output logic       done,
    output logic       timeout_seen
);
    logic [3:0] remaining;
    wire expires;

    assign expires = remaining == 4'd1;
    assign busy = remaining != 4'd0;

    always_ff @(posedge clk) begin
        if (!rst_n) begin
            remaining    <= '0;
            done         <= 1'b0;
            timeout_seen <= 1'b0;
        end else begin
            done <= expires;
            if (start) begin
                remaining    <= delay_cycles;
                timeout_seen <= 1'b0;
            end else begin
                if (busy)
                    remaining <= remaining - 4'd1;
                if (expires)
                    timeout_seen <= 1'b1;
            end
        end
    end
endmodule
